//! Package Manager ↔ Application Registry transactions.
//!
//! The Android package manager (`pm`) is the authoritative source of truth for
//! whether a package is installed. [`AppRegistry`] is a persistent cache that
//! the launcher reads. This module keeps the two consistent across install,
//! update, uninstall, and interrupted-operation recovery.
//!
//! Invariants
//! ----------
//! 1. A Registry entry is set to `Installed` only after the Android package
//!    manager confirms the package is present.
//! 2. A failed install never leaves an `Installed` entry behind.
//! 3. A failed update restores the previous Registry snapshot when the previous
//!    version is still the one installed by the package manager.
//! 4. A failed uninstall never claims the package was removed; the snapshot is
//!    restored when the package manager still reports the package.
//! 5. A duplicate install never overwrites an existing installed entry.
//! 6. Unknown metadata is stored as unknown (`None`, `0`, or an empty activity
//!    name) and is never replaced with a fabricated default.
//! 7. Operations on the same package are serialized by a per-package lock.
//! 8. An intent journal is written to disk before the package manager is
//!    mutated. Startup recovery only resolves a journal entry when the package
//!    manager state is known; otherwise the entry stays unresolved.
//!
//! Signature policy
//! ----------------
//! APK inspection goes through the real `mark-apk-inspector` signature
//! verifier (APK Signature Scheme v2/v3). Unverified or unsupported results
//! are reported as [`SignatureVerification::Unsupported`] and the default
//! [`TransactionPolicy`] refuses to install or update such packages. Callers
//! may explicitly opt out with [`TransactionPolicy::allowing_unverified_signatures`],
//! which records that absence of verification is a policy decision, not a
//! successful verification.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use async_trait::async_trait;
use mai_core::{AppConfig, AppId, AppMetadata, AppRegistry, InstallState, RegisteredApp};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::fs;
use tokio::sync::Mutex;
use tracing::{info, warn};
use uuid::Uuid;

use crate::apk_installer::ApkInstaller;
use crate::types::{PackageManagerConfig, SignatureVerification, VerifiedSignature};
use crate::{PackageInfo, PackageManagerError, PackageManagerResult};
use mark_apk_inspector::signature::ApkSignatureStatus;

impl From<mai_core::RegistryError> for PackageManagerError {
    fn from(error: mai_core::RegistryError) -> Self {
        PackageManagerError::DatabaseError(error.to_string())
    }
}

/// Metadata produced by inspecting an APK, before anything is installed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApkInspection {
    /// Package identity declared by the manifest.
    pub package_name: String,
    /// Version code as declared by the manifest; `None` means unknown.
    pub version_code: Option<i64>,
    /// Version name as declared by the manifest; `None` means unknown.
    pub version_name: Option<String>,
    /// Application label as declared by the manifest; `None` means unknown.
    pub label: Option<String>,
    /// Manifest activity or alias with a `MAIN`/`LAUNCHER` intent filter.
    pub launcher_activity: Option<String>,
    /// Declared `minSdkVersion`; `None` means unknown.
    pub min_sdk_version: Option<u32>,
    /// Declared `targetSdkVersion`; `None` means unknown.
    pub target_sdk_version: Option<u32>,
    /// Permissions requested by the manifest (never inferred).
    pub requested_permissions: Vec<String>,
    /// Native ABI directories present in the APK (empty for pure Dalvik/ART APKs).
    #[serde(default)]
    pub supported_abis: Vec<String>,
    pub has_native_x86_64: bool,
    pub has_native_arm64: bool,
    pub needs_arm_translation: bool,
    /// Signature verification result. Backends without a verifier must report
    /// [`SignatureVerification::Unsupported`].
    pub signature: SignatureVerification,
    /// Verified signer certificate SHA-256 (64 hex chars), or `None` when not verified.
    #[serde(default)]
    pub signer_sha256: Option<String>,
    /// SHA-256 of the exact bytes that were inspected.
    pub sha256: String,
    pub size_bytes: u64,
}

/// Map the inspector's APK signature status onto the package manager's
/// [`SignatureVerification`] result.
pub(crate) fn signature_verification_from_status(
    status: &mark_apk_inspector::signature::ApkSignatureStatus,
) -> SignatureVerification {
    match status {
        ApkSignatureStatus::Verified(details) => SignatureVerification::Verified {
            verifier: VerifiedSignature::from_apk(details),
        },
        ApkSignatureStatus::Invalid(reason) => SignatureVerification::Invalid(reason.clone()),
        ApkSignatureStatus::Unsigned | ApkSignatureStatus::Unsupported(_) => {
            SignatureVerification::Unsupported
        }
    }
}

impl ApkInspection {
    /// Build the Registry metadata for this inspection.
    ///
    /// Missing launcher metadata remains empty; no activity is guessed.
    pub fn to_app_metadata(&self) -> AppMetadata {
        let supports_native_x86_64 =
            self.has_native_x86_64 || self.supported_abis.iter().any(|abi| abi == "x86_64");
        let supports_native_x86 = self.supported_abis.iter().any(|abi| abi == "x86");
        let supports_native_arm64 =
            self.has_native_arm64 || self.supported_abis.iter().any(|abi| abi == "arm64-v8a");
        let supports_native_arm32 = self
            .supported_abis
            .iter()
            .any(|abi| abi == "armeabi-v7a" || abi == "armeabi");
        // Android's 64-bit abilist prioritizes `arm64-v8a` over 32-bit `x86`,
        // so an `arm64-v8a` + `x86` APK (without `x86_64`) still requires ARM translation.
        let requires_arm_translation = if self.supported_abis.is_empty() {
            !supports_native_x86_64
                && (self.needs_arm_translation
                    || supports_native_arm64
                    || (supports_native_arm32 && !supports_native_x86))
        } else {
            !supports_native_x86_64
                && (supports_native_arm64 || (supports_native_arm32 && !supports_native_x86))
        };

        AppMetadata {
            package_name: self.package_name.clone(),
            activity_name: self.launcher_activity.clone().unwrap_or_default(),
            // An absent manifest label stays unknown; it is never fabricated
            // from the package name.
            label: self.label.clone().unwrap_or_default(),
            version_name: self.version_name.clone().unwrap_or_default(),
            version_code: self.version_code.unwrap_or(0),
            icon_path: None,
            categories: Vec::new(),
            permissions: self.requested_permissions.clone(),
            min_sdk_version: self
                .min_sdk_version
                .and_then(|value| i32::try_from(value).ok())
                .unwrap_or(0),
            target_sdk_version: self
                .target_sdk_version
                .and_then(|value| i32::try_from(value).ok())
                .unwrap_or(0),
            supports_native_x86_64,
            supports_native_x86,
            supports_native_arm64,
            supports_native_arm32,
            requires_arm_translation,
            icon_data: None,
            signer_sha256: self
                .signer_sha256
                .clone()
                .or_else(|| self.signature.signer_sha256().map(str::to_owned)),
        }
    }
}

/// Capability token proving that a mutating backend operation was authorized
/// by [`PackageTransactionManager`].
///
/// The token has no public constructor and no public accessor. External
/// crates can therefore implement [`PackageBackend`], but they cannot call
/// `install`/`uninstall` directly: only this crate can mint the authorization
/// required by those methods. This keeps the transaction policy gate
/// (`TransactionPolicy`, signature verification, journaling) on every public
/// mutating path.
///
/// The token is bound to the authorized operation, the inspected package and
/// (for install/update) the inspected APK digest, so a token minted for one
/// transaction cannot be replayed for a different package or file. It is not
/// `Clone` and carries no public fields.
///
/// The type is publicly nameable (it appears in the trait signature), but it
/// cannot be constructed outside this crate:
///
/// ```
/// use mai_package_manager::TransactionAuthorization;
///
/// fn accepts(_: &TransactionAuthorization) {}
/// ```
///
/// ```compile_fail
/// use mai_package_manager::TransactionAuthorization;
///
/// let _ = TransactionAuthorization::new(); // crate-private constructor
/// ```
///
/// ```compile_fail
/// use mai_package_manager::TransactionAuthorization;
///
/// let _ = TransactionAuthorization(()); // private tuple field
/// ```
///
/// ```compile_fail
/// use mai_package_manager::TransactionAuthorization;
///
/// // Fields are private; a token cannot be forged from parts.
/// let _ = TransactionAuthorization {
///     operation: mai_package_manager::TransactionOperation::Uninstall,
///     package_name: "com.example".to_string(),
///     expected_sha256: None,
///     transaction_id: uuid::Uuid::nil(),
/// };
/// ```
#[derive(Debug)]
pub struct TransactionAuthorization {
    operation: TransactionOperation,
    package_name: String,
    expected_sha256: Option<String>,
    transaction_id: Uuid,
}

impl TransactionAuthorization {
    /// Mint an authorization token. Crate-private by design.
    pub(crate) fn new(
        operation: TransactionOperation,
        package_name: impl Into<String>,
        expected_sha256: Option<String>,
        transaction_id: Uuid,
    ) -> Self {
        Self {
            operation,
            package_name: package_name.into(),
            expected_sha256,
            transaction_id,
        }
    }

    /// Operation this token authorizes. Crate-private: it is an audit aid for
    /// the backend, not an externally forgeable capability.
    pub(crate) fn operation(&self) -> TransactionOperation {
        self.operation
    }

    /// Package this token authorizes.
    pub(crate) fn package_name(&self) -> &str {
        &self.package_name
    }

    /// Inspected APK digest this token authorizes, when the operation installs
    /// bytes.
    pub(crate) fn expected_sha256(&self) -> Option<&str> {
        self.expected_sha256.as_deref()
    }

    /// Transaction identifier used for journal correlation.
    pub(crate) fn transaction_id(&self) -> Uuid {
        self.transaction_id
    }
}

/// The package-manager operations a transaction engine needs.
///
/// The trait exists so fault-injection tests can drive every failure boundary
/// without a real Android container. It is not a fake backend for production:
/// [`ApkInstaller`] implements it with real `pm` commands.
#[async_trait]
pub trait PackageBackend: Send + Sync {
    /// Inspect an APK file without installing it.
    async fn inspect(&self, apk_path: &Path) -> PackageManagerResult<ApkInspection>;

    /// Install an APK whose inspected SHA-256 is `inspected_sha256`.
    ///
    /// The backend must refuse the install when the file no longer matches the
    /// digest or when `approved_permissions` is not the complete requested set.
    /// The [`TransactionAuthorization`] can only be minted by
    /// [`PackageTransactionManager`] after the transaction policy has passed.
    async fn install(
        &self,
        authorization: &TransactionAuthorization,
        apk_path: &Path,
        inspected_sha256: &str,
        approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo>;

    /// Uninstall a package and verify it is actually gone.
    ///
    /// Gated by [`TransactionAuthorization`] so reconciliation cannot be
    /// bypassed through a direct backend call.
    async fn uninstall(
        &self,
        authorization: &TransactionAuthorization,
        package_id: &str,
    ) -> PackageManagerResult<()>;

    /// Return whether the package manager reports the exact package installed.
    async fn is_installed(&self, package_id: &str) -> PackageManagerResult<bool>;

    /// Return the installed `versionCode`, or `None` when unknown.
    async fn installed_version_code(&self, package_id: &str) -> PackageManagerResult<Option<i64>>;

    /// Optionally query the authoritative installed signing certificate SHA-256
    /// directly from Android Package Manager when the local registry lacks one.
    async fn query_package_signer(
        &self,
        _package_id: &str,
    ) -> PackageManagerResult<Option<String>> {
        Ok(None)
    }
}

#[async_trait]
impl PackageBackend for ApkInstaller {
    async fn inspect(&self, apk_path: &Path) -> PackageManagerResult<ApkInspection> {
        mark_apk_inspector::apk::validate_standalone_apk_path(apk_path)
            .map_err(|error| PackageManagerError::InvalidPackage(error.to_string()))?;
        let bytes = crate::apk_installer::read_apk_file(apk_path).await?;
        let info = mark_apk_inspector::apk::inspect_apk(&bytes)
            .map_err(|error| PackageManagerError::InvalidPackage(error.to_string()))?;
        let signature = signature_verification_from_status(&info.signature);
        let signer_sha256 = signature.signer_sha256().map(str::to_owned);

        Ok(ApkInspection {
            package_name: info.package_name,
            version_code: info
                .version_code
                .and_then(|value| i64::try_from(value).ok()),
            version_name: info.version_name,
            label: info.application_label,
            launcher_activity: info.launcher_activity,
            min_sdk_version: info.min_sdk_version,
            target_sdk_version: info.target_sdk_version,
            requested_permissions: info.requested_permissions,
            supported_abis: info.supported_abis,
            has_native_x86_64: info.has_native_x86_64,
            has_native_arm64: info.has_native_arm64,
            needs_arm_translation: info.needs_arm_translation,
            // Map the real signature verdict; `Unsigned` and
            // `Unsupported` both fail closed unless the policy opts out.
            signature,
            signer_sha256,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            size_bytes: bytes.len() as u64,
        })
    }

    async fn install(
        &self,
        authorization: &TransactionAuthorization,
        apk_path: &Path,
        inspected_sha256: &str,
        approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo> {
        // The production backend enforces the capability token even though a
        // third-party `PackageBackend` implementation could ignore it. This is
        // the boundary that keeps the real APK installer from acting on a
        // token minted for another operation, package or file.
        if !matches!(
            authorization.operation(),
            TransactionOperation::Install | TransactionOperation::Update
        ) {
            return Err(PackageManagerError::PermissionDenied(
                "authorization token does not permit an install or update".to_string(),
            ));
        }
        if authorization.expected_sha256() != Some(inspected_sha256) {
            return Err(PackageManagerError::PermissionDenied(
                "authorization token is not bound to the inspected APK digest".to_string(),
            ));
        }
        tracing::debug!(
            transaction = %authorization.transaction_id(),
            package = authorization.package_name(),
            "authorized APK install"
        );

        let info = self
            .install_apk_after_permission_review_checked(
                apk_path,
                approved_permissions,
                inspected_sha256,
            )
            .await?;

        if info.id != authorization.package_name() {
            return Err(PackageManagerError::PermissionDenied(format!(
                "APK installed package '{}' but the authorization token was minted for '{}'",
                info.id,
                authorization.package_name()
            )));
        }
        Ok(info)
    }

    async fn uninstall(
        &self,
        authorization: &TransactionAuthorization,
        package_id: &str,
    ) -> PackageManagerResult<()> {
        if authorization.operation() != TransactionOperation::Uninstall {
            return Err(PackageManagerError::PermissionDenied(
                "authorization token does not permit an uninstall".to_string(),
            ));
        }
        if authorization.package_name() != package_id {
            return Err(PackageManagerError::PermissionDenied(format!(
                "authorization token was minted for '{}', not '{package_id}'",
                authorization.package_name()
            )));
        }
        self.remove_package(package_id).await
    }

    async fn is_installed(&self, package_id: &str) -> PackageManagerResult<bool> {
        self.is_package_installed(package_id).await
    }

    async fn installed_version_code(&self, package_id: &str) -> PackageManagerResult<Option<i64>> {
        ApkInstaller::installed_version_code(self, package_id).await
    }
}

/// Policy for registry/package-manager transactions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionPolicy {
    /// Require a real signature verifier to accept the APK before installing.
    ///
    /// `true` by default. A backend that reports
    /// [`SignatureVerification::Unsupported`] is rejected.
    pub require_verified_signature: bool,
    /// Allow installing a version code lower than the installed one.
    pub allow_downgrade: bool,
}

impl Default for TransactionPolicy {
    fn default() -> Self {
        Self {
            require_verified_signature: true,
            allow_downgrade: false,
        }
    }
}

impl TransactionPolicy {
    /// Derive the transaction policy from the package manager configuration.
    pub fn from_config(config: &PackageManagerConfig) -> Self {
        Self {
            require_verified_signature: config.verify_signatures,
            allow_downgrade: config.allow_downgrade,
        }
    }

    /// Explicitly allow installing packages whose signature was not verified.
    ///
    /// This is an opt-out, not a verification. Every install still records
    /// `SignatureVerification::Unsupported`.
    pub fn allowing_unverified_signatures() -> Self {
        Self {
            require_verified_signature: false,
            allow_downgrade: false,
        }
    }
}

/// Journaled transaction operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransactionOperation {
    Install,
    Update,
    Uninstall,
}

/// Durable intent record written before the package manager is mutated.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub transaction_id: Uuid,
    pub operation: TransactionOperation,
    pub package_name: String,
    /// Registry snapshot taken before the operation.
    pub previous: Option<RegisteredApp>,
    /// Metadata to commit if an install/update completed.
    pub pending_metadata: Option<AppMetadata>,
    /// Configuration to use if an install completed.
    pub pending_config: Option<AppConfig>,
    /// APK path associated with the operation.
    pub apk_path: Option<PathBuf>,
    pub created_at: SystemTime,
}

/// Result of `verify`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub package_name: String,
    pub package_manager_installed: bool,
    pub registry_installed: bool,
    pub consistent: bool,
}

/// Result of `reconcile`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reconciliation {
    pub package_name: String,
    pub package_manager_installed: bool,
    pub changed: bool,
    pub detail: String,
}

/// Result of `uninstall`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallOutcome {
    pub package_name: String,
    /// Whether this call removed the package from the package manager.
    pub package_removed: bool,
    /// Whether a Registry entry was removed.
    pub registry_removed: bool,
}

/// Result of startup recovery.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RecoveryReport {
    pub resolved: Vec<String>,
    pub unresolved: Vec<String>,
}

impl RecoveryReport {
    /// True when every journal entry reached a known state.
    pub fn is_complete(&self) -> bool {
        self.unresolved.is_empty()
    }
}

enum RecoveryStep {
    Resolved(String),
    Unresolved(String),
}

/// Serialized Package Manager ↔ Registry transaction manager.
///
/// # Concurrency scope
///
/// Per-package locks are process-local and per-instance. Two
/// `PackageTransactionManager` values — in the same process, or in two
/// processes sharing a journal directory — do not serialize against each
/// other. The supported deployment is one coordinator per journal directory.
/// A second coordinator must not be started while the first may be writing;
/// filesystem-level locking is not implemented.
pub struct PackageTransactionManager {
    backend: Arc<dyn PackageBackend>,
    registry: Arc<AppRegistry>,
    journal_dir: PathBuf,
    policy: TransactionPolicy,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl PackageTransactionManager {
    /// Create a transaction manager.
    ///
    /// The journal directory is created by [`Self::initialize`].
    pub fn new(
        backend: Arc<dyn PackageBackend>,
        registry: Arc<AppRegistry>,
        journal_dir: PathBuf,
        policy: TransactionPolicy,
    ) -> Self {
        Self {
            backend,
            registry,
            journal_dir,
            policy,
            locks: Mutex::new(HashMap::new()),
        }
    }

    /// Create the journal directory and reconcile interrupted transactions.
    pub async fn initialize(&self) -> PackageManagerResult<RecoveryReport> {
        self.ensure_journal_dir().await?;
        self.recover().await
    }

    /// Journal directory used by this manager.
    pub fn journal_dir(&self) -> &Path {
        &self.journal_dir
    }

    /// Install an APK.
    ///
    /// The package must not already be installed. The Registry entry is
    /// created only after the package manager confirms the package.
    pub async fn install(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
    ) -> PackageManagerResult<RegisteredApp> {
        self.install_with_review(apk_path, approved_permissions, None)
            .await
    }

    /// Install an APK only when its package identity and digest still match
    /// the values shown to the user during permission review.
    pub async fn install_reviewed(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
    ) -> PackageManagerResult<RegisteredApp> {
        self.install_with_review(
            apk_path,
            approved_permissions,
            Some((reviewed_package_name, reviewed_sha256, None)),
        )
        .await
    }

    /// Install an APK only when its package identity, SHA-256 digest, and
    /// optionally its verified signer certificate fingerprint match the
    /// values presented during review.
    pub async fn install_reviewed_with_signer(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
        reviewed_signer_sha256: Option<&str>,
    ) -> PackageManagerResult<RegisteredApp> {
        self.install_with_review(
            apk_path,
            approved_permissions,
            Some((
                reviewed_package_name,
                reviewed_sha256,
                reviewed_signer_sha256,
            )),
        )
        .await
    }

    async fn install_with_review(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        reviewed_identity: Option<(&str, &str, Option<&str>)>,
    ) -> PackageManagerResult<RegisteredApp> {
        let inspection = self.backend.inspect(apk_path).await?;
        if let Some((reviewed_package, reviewed_sha256, reviewed_signer)) = reviewed_identity {
            validate_reviewed_identity(
                &inspection,
                reviewed_package,
                reviewed_sha256,
                reviewed_signer,
            )?;
        }
        self.validate_inspection(&inspection, approved_permissions)?;

        let lock = self.package_lock(&inspection.package_name).await;
        let _guard = lock.lock().await;

        let current = self.backend.inspect(apk_path).await?;
        if current.package_name != inspection.package_name || current.sha256 != inspection.sha256 {
            return Err(PackageManagerError::ChecksumMismatch {
                package: inspection.package_name,
                expected: inspection.sha256,
                actual: current.sha256,
            });
        }
        self.validate_inspection(&current, approved_permissions)?;
        self.ensure_no_pending_transactions(&current.package_name)
            .await?;

        if self.backend.is_installed(&current.package_name).await? {
            return Err(PackageManagerError::PackageAlreadyInstalled(
                current.package_name,
            ));
        }

        let metadata = current.to_app_metadata();
        let config = AppConfig {
            app_id: AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            ),
            metadata: metadata.clone(),
            ..Default::default()
        };
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Install,
            package_name: current.package_name.clone(),
            previous: None,
            pending_metadata: Some(metadata),
            pending_config: Some(config),
            apk_path: Some(apk_path.to_path_buf()),
            created_at: SystemTime::now(),
        };
        self.write_journal(&journal).await?;

        let result = self
            .perform_install(apk_path, &current, approved_permissions, &journal)
            .await;

        match result {
            Ok(()) => match self.registry.get_by_package(&current.package_name).await {
                Some(app) if matches!(app.install_state, InstallState::Installed) => {
                    if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                        return Err(PackageManagerError::TransactionFailed(format!(
                            "install of {} committed, but journal cleanup failed: {cleanup_error}",
                            current.package_name
                        )));
                    }
                    info!(
                        "Install transaction committed for {} ({})",
                        current.package_name, app.app_id
                    );
                    Ok(app)
                }
                _ => Err(PackageManagerError::TransactionFailed(format!(
                    "install of {} completed but the registry did not report an installed entry",
                    current.package_name
                ))),
            },
            Err(error) => Err(self.handle_install_failure(&journal, error).await),
        }
    }

    /// Update a registered, installed package.
    ///
    /// The previous Registry snapshot is preserved until the new version is
    /// confirmed by the package manager.
    pub async fn update(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
    ) -> PackageManagerResult<RegisteredApp> {
        self.update_with_review(apk_path, approved_permissions, None)
            .await
    }

    /// Update an APK only when its package identity and digest still match
    /// the values shown to the user during permission review.
    pub async fn update_reviewed(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
    ) -> PackageManagerResult<RegisteredApp> {
        self.update_with_review(
            apk_path,
            approved_permissions,
            Some((reviewed_package_name, reviewed_sha256, None)),
        )
        .await
    }

    /// Update an APK only when its package identity, SHA-256 digest, and
    /// optionally its verified signer certificate fingerprint match the
    /// values presented during review.
    pub async fn update_reviewed_with_signer(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        reviewed_package_name: &str,
        reviewed_sha256: &str,
        reviewed_signer_sha256: Option<&str>,
    ) -> PackageManagerResult<RegisteredApp> {
        self.update_with_review(
            apk_path,
            approved_permissions,
            Some((
                reviewed_package_name,
                reviewed_sha256,
                reviewed_signer_sha256,
            )),
        )
        .await
    }

    async fn update_with_review(
        &self,
        apk_path: &Path,
        approved_permissions: &[String],
        reviewed_identity: Option<(&str, &str, Option<&str>)>,
    ) -> PackageManagerResult<RegisteredApp> {
        let inspection = self.backend.inspect(apk_path).await?;
        if let Some((reviewed_package, reviewed_sha256, reviewed_signer)) = reviewed_identity {
            validate_reviewed_identity(
                &inspection,
                reviewed_package,
                reviewed_sha256,
                reviewed_signer,
            )?;
        }
        self.validate_inspection(&inspection, approved_permissions)?;

        let lock = self.package_lock(&inspection.package_name).await;
        let _guard = lock.lock().await;

        let current = self.backend.inspect(apk_path).await?;
        if current.package_name != inspection.package_name || current.sha256 != inspection.sha256 {
            return Err(PackageManagerError::ChecksumMismatch {
                package: inspection.package_name,
                expected: inspection.sha256,
                actual: current.sha256,
            });
        }
        self.validate_inspection(&current, approved_permissions)?;
        self.ensure_no_pending_transactions(&current.package_name)
            .await?;

        let previous = self
            .registry
            .get_by_package(&current.package_name)
            .await
            .ok_or_else(|| {
                PackageManagerError::PackageNotFound(format!(
                    "{} is not registered; use install() instead",
                    current.package_name
                ))
            })?;
        if !matches!(previous.install_state, InstallState::Installed) {
            return Err(PackageManagerError::TransactionFailed(format!(
                "{} is not in the installed state ({:?})",
                previous.app_id, previous.install_state
            )));
        }
        if !self.backend.is_installed(&current.package_name).await? {
            return Err(PackageManagerError::TransactionFailed(format!(
                "registry reports {} installed but the package manager reports it absent",
                current.package_name
            )));
        }

        if self.policy.require_verified_signature {
            let mut effective_previous = previous.metadata.clone();
            if effective_previous.signer_sha256.is_none()
                && let Ok(Some(live_signer)) = self
                    .backend
                    .query_package_signer(&current.package_name)
                    .await
                && is_sha256_hex(&live_signer)
            {
                effective_previous.signer_sha256 = Some(live_signer);
            }
            validate_update_signing_continuity(&effective_previous, &current)?;
        }

        let installed_version = self
            .backend
            .installed_version_code(&current.package_name)
            .await?;
        if !self.policy.allow_downgrade {
            match (installed_version, current.version_code) {
                (Some(installed), Some(candidate)) if candidate < installed => {
                    return Err(PackageManagerError::DowngradeNotAllowed(format!(
                        "{}: installed version code {installed}, candidate {candidate}",
                        current.package_name
                    )));
                }
                (Some(_), Some(_)) => {}
                // F.13 M-2/M-3: an unknown version code means the update
                // cannot be proven to be a non-downgrade. Refuse instead of
                // skipping the check (the previous behavior) unless the
                // policy explicitly allows downgrades.
                _ => {
                    return Err(PackageManagerError::DowngradeNotAllowed(format!(
                        "{}: installed or candidate version code is unknown, so the update cannot be proven non-downgrading; set allow_downgrade to accept this risk",
                        current.package_name
                    )));
                }
            }
        }

        let metadata = current.to_app_metadata();
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Update,
            package_name: current.package_name.clone(),
            previous: Some(previous.clone()),
            pending_metadata: Some(metadata),
            pending_config: Some(previous.config.clone()),
            apk_path: Some(apk_path.to_path_buf()),
            created_at: SystemTime::now(),
        };
        self.write_journal(&journal).await?;

        if let Err(error) = self.registry.mark_updating(&previous.app_id).await {
            if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                return Err(PackageManagerError::TransactionFailed(format!(
                    "could not mark {} updating ({error}); journal cleanup also failed: {cleanup_error}",
                    previous.app_id
                )));
            }
            return Err(error.into());
        }

        match self
            .perform_update(
                apk_path,
                &current,
                approved_permissions,
                &previous,
                &journal,
            )
            .await
        {
            Ok(app) => {
                if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "update of {} committed, but journal cleanup failed: {cleanup_error}",
                        current.package_name
                    )));
                }
                info!(
                    "Update transaction committed for {} ({})",
                    current.package_name, app.app_id
                );
                Ok(app)
            }
            Err(error) => Err(self.handle_update_failure(&journal, &previous, error).await),
        }
    }

    /// Uninstall a package and reconcile the Registry entry.
    ///
    /// When the package manager already reports the package absent, the entry
    /// is removed instead of claiming a removal that did not happen.
    pub async fn uninstall(&self, package_name: &str) -> PackageManagerResult<UninstallOutcome> {
        let lock = self.package_lock(package_name).await;
        let _guard = lock.lock().await;

        self.ensure_no_pending_transactions(package_name).await?;

        let registered = self.registry.get_by_package(package_name).await;
        if !self.backend.is_installed(package_name).await? {
            let mut registry_removed = false;
            if let Some(app) = registered
                && matches!(
                    app.install_state,
                    InstallState::Installed
                        | InstallState::Installing
                        | InstallState::Updating
                        | InstallState::Uninstalling
                )
            {
                self.registry.unregister(&app.app_id).await?;
                registry_removed = true;
            }
            return Ok(UninstallOutcome {
                package_name: package_name.to_string(),
                package_removed: false,
                registry_removed,
            });
        }

        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Uninstall,
            package_name: package_name.to_string(),
            previous: registered.clone(),
            pending_metadata: None,
            pending_config: None,
            apk_path: registered.as_ref().and_then(|app| app.apk_path.clone()),
            created_at: SystemTime::now(),
        };
        self.write_journal(&journal).await?;

        if let Some(app) = &registered
            && let Err(error) = self.registry.mark_uninstalling(&app.app_id).await
        {
            if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                return Err(PackageManagerError::TransactionFailed(format!(
                    "could not mark {} uninstalling ({error}); journal cleanup also failed: {cleanup_error}",
                    app.app_id
                )));
            }
            return Err(error.into());
        }

        if let Err(error) = self
            .backend
            .uninstall(
                &TransactionAuthorization::new(
                    TransactionOperation::Uninstall,
                    package_name.to_string(),
                    None,
                    journal.transaction_id,
                ),
                package_name,
            )
            .await
        {
            match self.backend.is_installed(package_name).await {
                Ok(false) => {
                    // Removal succeeded despite a non-zero/ambiguous result.
                    warn!(
                        "uninstall of {} reported an error but the package is confirmed absent: {}",
                        package_name, error
                    );
                }
                Ok(true) => {
                    self.restore_registry_snapshot(registered.as_ref()).await?;
                    if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                        return Err(PackageManagerError::TransactionFailed(format!(
                            "{error}; previous registry snapshot restored, but journal cleanup failed: {cleanup_error}"
                        )));
                    }
                    return Err(error);
                }
                Err(query_error) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "uninstall of {} failed ({error}) and package-manager state is unknown: {query_error}; journal retained",
                        package_name
                    )));
                }
            }
        }

        match self.backend.is_installed(package_name).await {
            Ok(false) => {}
            Ok(true) => {
                self.restore_registry_snapshot(registered.as_ref()).await?;
                if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "package manager still reports {package_name} installed after uninstall; previous registry snapshot restored, but journal cleanup failed: {cleanup_error}"
                    )));
                }
                return Err(PackageManagerError::RemovalFailed(format!(
                    "package manager still reports {package_name} installed after uninstall"
                )));
            }
            Err(query_error) => {
                return Err(PackageManagerError::TransactionFailed(format!(
                    "uninstall of {} could not be verified ({query_error}); journal retained",
                    package_name
                )));
            }
        }

        let mut registry_removed = false;
        if let Some(app) = registered {
            match self.registry.unregister(&app.app_id).await {
                Ok(()) => registry_removed = true,
                Err(error) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "{} was removed from the package manager, but registry entry {} could not be removed: {error}; journal retained",
                        package_name, app.app_id
                    )));
                }
            }
        }

        if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
            return Err(PackageManagerError::TransactionFailed(format!(
                "uninstall of {package_name} committed, but journal cleanup failed: {cleanup_error}"
            )));
        }
        info!("Uninstall transaction committed for {package_name}");
        Ok(UninstallOutcome {
            package_name: package_name.to_string(),
            package_removed: true,
            registry_removed,
        })
    }

    /// Compare package-manager state with the Registry for one package.
    pub async fn verify(&self, package_name: &str) -> PackageManagerResult<VerificationReport> {
        let installed = self.backend.is_installed(package_name).await?;
        let registered = self.registry.get_by_package(package_name).await;
        let registry_installed = registered
            .as_ref()
            .is_some_and(|app| matches!(app.install_state, InstallState::Installed));

        Ok(VerificationReport {
            package_name: package_name.to_string(),
            package_manager_installed: installed,
            registry_installed,
            consistent: installed == registry_installed,
        })
    }

    /// Reconcile one package's Registry entry with package-manager state.
    ///
    /// Conservative by design: it only removes a stale entry when the package
    /// manager confirms absence. It never creates an installed entry.
    pub async fn reconcile(&self, package_name: &str) -> PackageManagerResult<Reconciliation> {
        let lock = self.package_lock(package_name).await;
        let _guard = lock.lock().await;

        let installed = self.backend.is_installed(package_name).await?;
        let registered = self.registry.get_by_package(package_name).await;

        if installed {
            let detail = match &registered {
                Some(app) => format!(
                    "package is installed; registry state {:?} left unchanged",
                    app.install_state
                ),
                None => "package is installed but unregistered; no entry created".to_string(),
            };
            return Ok(Reconciliation {
                package_name: package_name.to_string(),
                package_manager_installed: true,
                changed: false,
                detail,
            });
        }

        match registered {
            Some(app)
                if matches!(
                    app.install_state,
                    InstallState::Installed
                        | InstallState::Installing
                        | InstallState::Updating
                        | InstallState::Uninstalling
                ) =>
            {
                self.registry.unregister(&app.app_id).await?;
                Ok(Reconciliation {
                    package_name: package_name.to_string(),
                    package_manager_installed: false,
                    changed: true,
                    detail: format!(
                        "removed stale registry entry {}; package manager confirms absence",
                        app.app_id
                    ),
                })
            }
            Some(app) => Ok(Reconciliation {
                package_name: package_name.to_string(),
                package_manager_installed: false,
                changed: false,
                detail: format!(
                    "package absent; registry entry {} left unchanged ({:?})",
                    app.app_id, app.install_state
                ),
            }),
            None => Ok(Reconciliation {
                package_name: package_name.to_string(),
                package_manager_installed: false,
                changed: false,
                detail: "package absent and unregistered".to_string(),
            }),
        }
    }

    /// Resolve every journal entry left by an interrupted process.
    ///
    /// An entry is only closed when package-manager state is known. Unknown
    /// state leaves the entry in place and is reported in
    /// [`RecoveryReport::unresolved`].
    pub async fn recover(&self) -> PackageManagerResult<RecoveryReport> {
        fs::create_dir_all(&self.journal_dir)
            .await
            .map_err(PackageManagerError::IoError)?;

        let mut report = RecoveryReport::default();
        let mut directory = fs::read_dir(&self.journal_dir)
            .await
            .map_err(PackageManagerError::IoError)?;

        while let Some(entry) = directory
            .next_entry()
            .await
            .map_err(PackageManagerError::IoError)?
        {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }

            let data = match fs::read(&path).await {
                Ok(data) => data,
                Err(error) => {
                    report
                        .unresolved
                        .push(format!("{}: {error}", path.display()));
                    continue;
                }
            };
            let journal: JournalEntry = match serde_json::from_slice(&data) {
                Ok(journal) => journal,
                Err(error) => {
                    report
                        .unresolved
                        .push(format!("{}: {error}", path.display()));
                    continue;
                }
            };

            match self.recover_entry(&journal).await {
                Ok(RecoveryStep::Resolved(detail)) => {
                    if let Err(error) = fs::remove_file(&path).await {
                        report.unresolved.push(format!(
                            "{} resolved but journal could not be removed: {error}",
                            journal.package_name
                        ));
                        continue;
                    }
                    report
                        .resolved
                        .push(format!("{}: {detail}", journal.package_name));
                }
                Ok(RecoveryStep::Unresolved(detail)) => report
                    .unresolved
                    .push(format!("{}: {detail}", journal.package_name)),
                Err(error) => report
                    .unresolved
                    .push(format!("{}: {error}", journal.package_name)),
            }
        }

        Ok(report)
    }

    /// Resolve any journal entry that a previous transaction for this package
    /// left behind before a new operation touches the package manager.
    ///
    /// This closes the case where a caller ignores [`Self::initialize`] and
    /// starts a new operation while an older journal is still pending. A
    /// journal that cannot be resolved blocks the new operation rather than
    /// letting two intents overlap.
    async fn ensure_no_pending_transactions(&self, package_name: &str) -> PackageManagerResult<()> {
        let mut directory = match fs::read_dir(&self.journal_dir).await {
            Ok(directory) => directory,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(PackageManagerError::IoError(error)),
        };

        while let Some(entry) = directory
            .next_entry()
            .await
            .map_err(PackageManagerError::IoError)?
        {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }

            let data = match fs::read(&path).await {
                Ok(data) => data,
                Err(error) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "cannot start a transaction for {package_name}: journal {} could not be read: {error}",
                        path.display()
                    )));
                }
            };
            let journal: JournalEntry = match serde_json::from_slice(&data) {
                Ok(journal) => journal,
                Err(error) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "cannot start a transaction for {package_name}: journal {} is unreadable: {error}",
                        path.display()
                    )));
                }
            };
            if journal.package_name != package_name {
                continue;
            }

            match self.recover_entry(&journal).await {
                Ok(RecoveryStep::Resolved(detail)) => {
                    if let Err(error) = fs::remove_file(&path).await {
                        return Err(PackageManagerError::TransactionFailed(format!(
                            "resolved a pending transaction for {package_name} ({detail}) but could not remove {}: {error}",
                            path.display()
                        )));
                    }
                    info!(
                        "Resolved a pending transaction for {} before a new operation: {}",
                        package_name, detail
                    );
                }
                Ok(RecoveryStep::Unresolved(detail)) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "a previous transaction for {package_name} is unresolved ({detail}); refusing to start a new one"
                    )));
                }
                Err(error) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "a previous transaction for {package_name} could not be resolved: {error}"
                    )));
                }
            }
        }

        Ok(())
    }

    async fn perform_install(
        &self,
        apk_path: &Path,
        inspection: &ApkInspection,
        approved_permissions: &[String],
        journal: &JournalEntry,
    ) -> PackageManagerResult<()> {
        self.backend
            .install(
                &TransactionAuthorization::new(
                    TransactionOperation::Install,
                    inspection.package_name.clone(),
                    Some(inspection.sha256.clone()),
                    journal.transaction_id,
                ),
                apk_path,
                &inspection.sha256,
                approved_permissions,
            )
            .await?;

        // Independent transaction-boundary confirmation: the package must be
        // visible to the package manager before the Registry may claim it.
        if !self.backend.is_installed(&inspection.package_name).await? {
            return Err(PackageManagerError::InstallationFailed(format!(
                "package manager did not confirm {} after install",
                inspection.package_name
            )));
        }
        self.verify_installed_version(&inspection.package_name, inspection.version_code)
            .await?;

        let metadata = inspection.to_app_metadata();
        let config = AppConfig {
            app_id: AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            ),
            metadata: metadata.clone(),
            ..Default::default()
        };
        self.registry
            .commit_fresh_install(metadata, config, journal.apk_path.clone())
            .await?;
        Ok(())
    }

    async fn perform_update(
        &self,
        apk_path: &Path,
        inspection: &ApkInspection,
        approved_permissions: &[String],
        previous: &RegisteredApp,
        journal: &JournalEntry,
    ) -> PackageManagerResult<RegisteredApp> {
        self.backend
            .install(
                &TransactionAuthorization::new(
                    TransactionOperation::Update,
                    inspection.package_name.clone(),
                    Some(inspection.sha256.clone()),
                    journal.transaction_id,
                ),
                apk_path,
                &inspection.sha256,
                approved_permissions,
            )
            .await?;

        if !self.backend.is_installed(&inspection.package_name).await? {
            return Err(PackageManagerError::InstallationFailed(format!(
                "package manager did not confirm {} after update",
                inspection.package_name
            )));
        }
        self.verify_installed_version(&inspection.package_name, inspection.version_code)
            .await?;

        let metadata = inspection.to_app_metadata();
        let target_id = if !metadata.activity_name.is_empty()
            && metadata.activity_name != previous.metadata.activity_name
        {
            self.registry
                .refresh_launcher_activity(&previous.app_id, metadata.activity_name.clone())
                .await?
        } else {
            previous.app_id.clone()
        };
        self.registry
            .commit_verified_install(&target_id, metadata, journal.apk_path.clone())
            .await?;

        self.registry.get(&target_id).await.ok_or_else(|| {
            PackageManagerError::DatabaseError(format!(
                "registry entry {} disappeared after a committed update",
                target_id
            ))
        })
    }

    async fn verify_installed_version(
        &self,
        package_name: &str,
        expected: Option<i64>,
    ) -> PackageManagerResult<()> {
        let Some(expected) = expected else {
            return Ok(());
        };
        match self.backend.installed_version_code(package_name).await? {
            Some(actual) if actual == expected => Ok(()),
            Some(actual) => Err(PackageManagerError::VerificationFailed(format!(
                "package manager reports version code {actual} for {package_name}, but the inspected APK declares {expected}"
            ))),
            // Fail closed: a known expected version that the package manager
            // cannot confirm means the installed bytes are unverified. The
            // previous behavior logged a warning and claimed success.
            None => Err(PackageManagerError::VerificationFailed(format!(
                "package manager did not report a version code for {package_name}; the inspected version {expected} could not be confirmed"
            ))),
        }
    }

    fn validate_inspection(
        &self,
        inspection: &ApkInspection,
        approved_permissions: &[String],
    ) -> PackageManagerResult<()> {
        if inspection.package_name.trim().is_empty() {
            return Err(PackageManagerError::InvalidPackage(
                "APK manifest does not declare a package name".to_string(),
            ));
        }

        match &inspection.signature {
            SignatureVerification::Verified { .. } => {}
            SignatureVerification::Unsupported if !self.policy.require_verified_signature => {
                warn!(
                    "installing {} without signature verification: no verifier is available and the policy allows it",
                    inspection.package_name
                );
            }
            SignatureVerification::Unsupported => {
                return Err(PackageManagerError::VerificationFailed(format!(
                    "APK signature verification is unsupported for {}; refusing to install an unverified package (set TransactionPolicy::allowing_unverified_signatures only with explicit authorization)",
                    inspection.package_name
                )));
            }
            SignatureVerification::Invalid(reason) => {
                return Err(PackageManagerError::VerificationFailed(format!(
                    "APK signature for {} was rejected: {reason}",
                    inspection.package_name
                )));
            }
        }

        if !permission_review_matches(&inspection.requested_permissions, approved_permissions) {
            return Err(PackageManagerError::PermissionDenied(
                "APK requested permissions require an explicit complete permission review"
                    .to_string(),
            ));
        }
        Ok(())
    }

    async fn handle_install_failure(
        &self,
        journal: &JournalEntry,
        error: PackageManagerError,
    ) -> PackageManagerError {
        match self.backend.is_installed(&journal.package_name).await {
            Ok(false) => {
                if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                    return PackageManagerError::TransactionFailed(format!(
                        "{error}; package manager confirms absence, but journal cleanup failed: {cleanup_error}"
                    ));
                }
                error
            }
            Ok(true) => PackageManagerError::TransactionFailed(format!(
                "{error}; the package is now present in the package manager but registration did not complete, so the journal is retained for recovery"
            )),
            Err(query_error) => PackageManagerError::TransactionFailed(format!(
                "{error}; package-manager state could not be queried ({query_error}); journal retained"
            )),
        }
    }

    async fn handle_update_failure(
        &self,
        journal: &JournalEntry,
        previous: &RegisteredApp,
        error: PackageManagerError,
    ) -> PackageManagerError {
        match self.backend.is_installed(&journal.package_name).await {
            Ok(false) => {
                if let Err(registry_error) = self
                    .registry
                    .mark_install_failed(
                        &previous.app_id,
                        format!("update failed and package is absent: {error}"),
                    )
                    .await
                {
                    return PackageManagerError::TransactionFailed(format!(
                        "{error}; package manager reports the package absent, but the registry could not be marked failed: {registry_error}; journal retained"
                    ));
                }
                if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                    return PackageManagerError::TransactionFailed(format!(
                        "{error}; package manager reports the package absent, but journal cleanup failed: {cleanup_error}"
                    ));
                }
                PackageManagerError::InstallationFailed(format!(
                    "{error}; package manager reports the package absent and the registry no longer claims it is installed"
                ))
            }
            Ok(true) => {
                let actual = self
                    .backend
                    .installed_version_code(&journal.package_name)
                    .await
                    .ok()
                    .flatten();
                let previous_code = previous.metadata.version_code;
                let pending_code = journal
                    .pending_metadata
                    .as_ref()
                    .map(|metadata| metadata.version_code)
                    .unwrap_or(0);
                if previous_code > 0 && actual == Some(previous_code) {
                    if let Err(registry_error) =
                        self.registry.restore_snapshot(previous.clone()).await
                    {
                        return PackageManagerError::TransactionFailed(format!(
                            "{error}; previous version {previous_code} is still installed, but the registry snapshot could not be restored: {registry_error}; journal retained"
                        ));
                    }
                    if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                        return PackageManagerError::TransactionFailed(format!(
                            "{error}; previous version {previous_code} confirmed installed and registry restored, but journal cleanup failed: {cleanup_error}"
                        ));
                    }
                    PackageManagerError::InstallationFailed(format!(
                        "{error}; previous version {previous_code} confirmed installed and the registry was restored"
                    ))
                } else if previous_code == 0 && pending_code == 0 {
                    // Neither side declares a version code, so the installed
                    // APK cannot be identified. Restore the last known-good
                    // snapshot instead of stranding the package mid-update.
                    if let Err(registry_error) =
                        self.registry.restore_snapshot(previous.clone()).await
                    {
                        return PackageManagerError::TransactionFailed(format!(
                            "{error}; both version codes are unknown and the registry snapshot could not be restored: {registry_error}; journal retained"
                        ));
                    }
                    if let Err(cleanup_error) = self.remove_journal(journal.transaction_id).await {
                        return PackageManagerError::TransactionFailed(format!(
                            "{error}; both version codes are unknown and registry restored, but journal cleanup failed: {cleanup_error}"
                        ));
                    }
                    PackageManagerError::InstallationFailed(format!(
                        "{error}; both version codes are unknown, so the previous registry snapshot was restored"
                    ))
                } else {
                    PackageManagerError::TransactionFailed(format!(
                        "{error}; the installed version is uncertain (reported {actual:?}, previous {previous_code}), so the journal is retained for recovery"
                    ))
                }
            }
            Err(query_error) => PackageManagerError::TransactionFailed(format!(
                "{error}; package-manager state could not be queried ({query_error}); journal retained"
            )),
        }
    }

    async fn restore_registry_snapshot(
        &self,
        snapshot: Option<&RegisteredApp>,
    ) -> PackageManagerResult<()> {
        if let Some(snapshot) = snapshot {
            self.registry.restore_snapshot(snapshot.clone()).await?;
        }
        Ok(())
    }

    async fn recover_entry(&self, journal: &JournalEntry) -> PackageManagerResult<RecoveryStep> {
        let installed = match self.backend.is_installed(&journal.package_name).await {
            Ok(installed) => installed,
            Err(error) => {
                return Ok(RecoveryStep::Unresolved(format!(
                    "package-manager state unknown: {error}"
                )));
            }
        };

        match journal.operation {
            TransactionOperation::Install => {
                if installed {
                    let metadata = journal.pending_metadata.clone().ok_or_else(|| {
                        PackageManagerError::TransactionFailed(
                            "install journal has no pending metadata".to_string(),
                        )
                    })?;
                    // If an entry already exists (for example the crash happened
                    // after the registry write but before the journal was
                    // removed), reconcile it in place and force a fresh persist.
                    if let Some(existing) =
                        self.registry.get_by_package(&journal.package_name).await
                    {
                        self.registry
                            .commit_verified_install(
                                &existing.app_id,
                                metadata,
                                journal.apk_path.clone(),
                            )
                            .await?;
                        return Ok(RecoveryStep::Resolved(
                            "install journal reconciled with the existing registry entry"
                                .to_string(),
                        ));
                    }

                    let config = journal.pending_config.clone().ok_or_else(|| {
                        PackageManagerError::TransactionFailed(
                            "install journal has no pending configuration".to_string(),
                        )
                    })?;
                    self.registry
                        .commit_fresh_install(metadata, config, journal.apk_path.clone())
                        .await?;
                    Ok(RecoveryStep::Resolved(
                        "completed install committed from journal".to_string(),
                    ))
                } else {
                    self.remove_active_entry_if_present(&journal.package_name)
                        .await?;
                    Ok(RecoveryStep::Resolved(
                        "install journal discarded; package manager reports the package absent"
                            .to_string(),
                    ))
                }
            }
            TransactionOperation::Update => {
                let previous = journal.previous.as_ref().ok_or_else(|| {
                    PackageManagerError::TransactionFailed(
                        "update journal has no previous snapshot".to_string(),
                    )
                })?;

                if !installed {
                    self.registry
                        .mark_install_failed(
                            &previous.app_id,
                            "update interrupted and package manager reports the package absent"
                                .to_string(),
                        )
                        .await?;
                    return Ok(RecoveryStep::Resolved(
                        "update journal closed; package absent and registry no longer claims installation"
                            .to_string(),
                    ));
                }

                let actual = match self
                    .backend
                    .installed_version_code(&journal.package_name)
                    .await
                {
                    Ok(version) => version,
                    Err(error) => {
                        return Ok(RecoveryStep::Unresolved(format!(
                            "installed version unknown: {error}"
                        )));
                    }
                };
                let pending = journal.pending_metadata.as_ref().ok_or_else(|| {
                    PackageManagerError::TransactionFailed(
                        "update journal has no pending metadata".to_string(),
                    )
                })?;
                let new_code = pending.version_code;
                let old_code = previous.metadata.version_code;

                if new_code > 0 && actual == Some(new_code) {
                    self.registry
                        .commit_verified_install(
                            &previous.app_id,
                            pending.clone(),
                            journal.apk_path.clone(),
                        )
                        .await?;
                    return Ok(RecoveryStep::Resolved(
                        "update committed at the new version".to_string(),
                    ));
                }
                if old_code > 0 && actual == Some(old_code) {
                    self.registry.restore_snapshot(previous.clone()).await?;
                    return Ok(RecoveryStep::Resolved(
                        "previous version restored after an interrupted update".to_string(),
                    ));
                }
                if old_code == 0 && new_code == 0 {
                    // Version comparison is impossible when both the previous
                    // entry and the pending inspection omit a version code.
                    // Restore the last known-good snapshot rather than leaving
                    // the package permanently mid-update.
                    self.registry.restore_snapshot(previous.clone()).await?;
                    return Ok(RecoveryStep::Resolved(
                        "update version codes are unknown; previous registry snapshot restored"
                            .to_string(),
                    ));
                }
                Ok(RecoveryStep::Unresolved(format!(
                    "installed version {actual:?} matches neither the previous ({old_code}) nor the pending ({new_code}) version"
                )))
            }
            TransactionOperation::Uninstall => {
                if installed {
                    self.restore_registry_snapshot(journal.previous.as_ref())
                        .await?;
                    Ok(RecoveryStep::Resolved(
                        "uninstall had not completed; registry restored".to_string(),
                    ))
                } else {
                    self.remove_active_entry_if_present(&journal.package_name)
                        .await?;
                    Ok(RecoveryStep::Resolved(
                        "uninstall completed; registry reconciled".to_string(),
                    ))
                }
            }
        }
    }

    async fn remove_active_entry_if_present(&self, package_name: &str) -> PackageManagerResult<()> {
        if let Some(app) = self.registry.get_by_package(package_name).await
            && matches!(
                app.install_state,
                InstallState::Installed
                    | InstallState::Installing
                    | InstallState::Updating
                    | InstallState::Uninstalling
            )
        {
            self.registry.unregister(&app.app_id).await?;
        }
        Ok(())
    }

    async fn package_lock(&self, package_name: &str) -> Arc<Mutex<()>> {
        let mut locks = self.locks.lock().await;
        locks
            .entry(package_name.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    fn journal_path(&self, transaction_id: Uuid) -> PathBuf {
        self.journal_dir.join(format!("{transaction_id}.json"))
    }

    async fn ensure_journal_dir(&self) -> PackageManagerResult<()> {
        if let Ok(meta) = fs::symlink_metadata(&self.journal_dir).await
            && meta.file_type().is_symlink()
        {
            return Err(PackageManagerError::TransactionFailed(format!(
                "refusing to use symlinked transaction journal directory {}",
                self.journal_dir.display()
            )));
        }
        fs::create_dir_all(&self.journal_dir)
            .await
            .map_err(PackageManagerError::IoError)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let meta = fs::symlink_metadata(&self.journal_dir)
                .await
                .map_err(PackageManagerError::IoError)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(PackageManagerError::TransactionFailed(format!(
                    "transaction journal directory {} is not a real directory",
                    self.journal_dir.display()
                )));
            }
            // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
            let expected_uid = unsafe { libc::geteuid() };
            if meta.uid() != expected_uid {
                return Err(PackageManagerError::TransactionFailed(format!(
                    "transaction journal directory {} is owned by UID {}, expected {}",
                    self.journal_dir.display(),
                    meta.uid(),
                    expected_uid
                )));
            }
            fs::set_permissions(&self.journal_dir, std::fs::Permissions::from_mode(0o700))
                .await
                .map_err(PackageManagerError::IoError)?;
        }
        Ok(())
    }

    async fn write_journal(&self, journal: &JournalEntry) -> PackageManagerResult<()> {
        self.ensure_journal_dir().await?;
        let path = self.journal_path(journal.transaction_id);
        let temporary = path.with_extension("json.tmp");
        if let Ok(meta) = fs::symlink_metadata(&temporary).await
            && meta.file_type().is_symlink()
        {
            return Err(PackageManagerError::TransactionFailed(format!(
                "refusing to write through symlinked journal temp file {}",
                temporary.display()
            )));
        }
        let data = serde_json::to_vec_pretty(journal)?;
        // Write to a temporary file, sync it, then rename so the journal
        // survives power loss.
        {
            let mut options = tokio::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
            }
            let mut file = options
                .open(&temporary)
                .await
                .map_err(PackageManagerError::IoError)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o600))
                    .await
                    .map_err(PackageManagerError::IoError)?;
            }
            tokio::io::AsyncWriteExt::write_all(&mut file, &data)
                .await
                .map_err(PackageManagerError::IoError)?;
            file.sync_all()
                .await
                .map_err(PackageManagerError::IoError)?;
        }
        fs::rename(&temporary, &path)
            .await
            .map_err(PackageManagerError::IoError)?;
        // Sync the parent directory so the rename is durable.
        if let Some(parent) = path.parent() {
            let dir = tokio::fs::File::open(parent)
                .await
                .map_err(PackageManagerError::IoError)?;
            dir.sync_all().await.map_err(PackageManagerError::IoError)?;
        }
        Ok(())
    }

    async fn remove_journal(&self, transaction_id: Uuid) -> PackageManagerResult<()> {
        let path = self.journal_path(transaction_id);
        match fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => {
                warn!(
                    "could not remove transaction journal {}: {error}",
                    path.display()
                );
                Err(PackageManagerError::IoError(error))
            }
        }
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate_reviewed_identity(
    inspection: &ApkInspection,
    reviewed_package_name: &str,
    reviewed_sha256: &str,
    reviewed_signer_sha256: Option<&str>,
) -> PackageManagerResult<()> {
    if reviewed_package_name != inspection.package_name {
        return Err(PackageManagerError::InvalidPackage(
            "APK package identity changed after permission review; inspect and confirm again"
                .to_string(),
        ));
    }
    if !is_sha256_hex(reviewed_sha256) {
        return Err(PackageManagerError::InvalidPackage(
            "reviewed APK SHA-256 is malformed".to_string(),
        ));
    }
    if !inspection.sha256.eq_ignore_ascii_case(reviewed_sha256) {
        return Err(PackageManagerError::ChecksumMismatch {
            package: inspection.package_name.clone(),
            expected: reviewed_sha256.to_string(),
            actual: inspection.sha256.clone(),
        });
    }
    if let Some(expected_signer) = reviewed_signer_sha256 {
        if !is_sha256_hex(expected_signer) {
            return Err(PackageManagerError::VerificationFailed(
                "reviewed APK signer SHA-256 is malformed".to_string(),
            ));
        }
        let actual_signer = inspection
            .signature
            .signer_sha256()
            .or(inspection.signer_sha256.as_deref())
            .ok_or_else(|| {
                PackageManagerError::VerificationFailed(format!(
                    "APK signer identity for {} could not be verified after review",
                    inspection.package_name
                ))
            })?;
        if !actual_signer.eq_ignore_ascii_case(expected_signer) {
            return Err(PackageManagerError::VerificationFailed(format!(
                "APK signer identity for {} changed after review (expected {expected_signer}, got {actual_signer})",
                inspection.package_name
            )));
        }
    }
    Ok(())
}

fn validate_update_signing_continuity(
    previous: &AppMetadata,
    candidate: &ApkInspection,
) -> PackageManagerResult<()> {
    let candidate_signer = candidate
        .signature
        .signer_sha256()
        .or(candidate.signer_sha256.as_deref())
        .filter(|value| is_sha256_hex(value))
        .ok_or_else(|| {
            PackageManagerError::VerificationFailed(format!(
                "update APK for {} does not provide a verified 64-hex signer certificate SHA-256",
                candidate.package_name
            ))
        })?;
    let Some(installed_signer) = previous.signer_sha256.as_deref() else {
        return Err(PackageManagerError::VerificationFailed(format!(
            "signing continuity cannot be verified for {}: installed package has no recorded verified signer fingerprint in MAI registry",
            candidate.package_name
        )));
    };
    if !is_sha256_hex(installed_signer) {
        return Err(PackageManagerError::VerificationFailed(format!(
            "signing continuity cannot be verified for {}: recorded installed signer fingerprint is malformed",
            candidate.package_name
        )));
    }
    if !installed_signer.eq_ignore_ascii_case(candidate_signer) {
        return Err(PackageManagerError::VerificationFailed(format!(
            "APK signing continuity violation for {}: installed signer {installed_signer} does not match update signer {candidate_signer}",
            candidate.package_name
        )));
    }
    Ok(())
}

fn permission_review_matches(requested: &[String], approved: &[String]) -> bool {
    let mut requested = requested.to_vec();
    let mut approved = approved.to_vec();
    requested.sort();
    requested.dedup();
    approved.sort();
    approved.dedup();
    requested == approved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AndroidPackageMetadata;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use tempfile::TempDir;
    use tokio::fs;
    use tokio::sync::Mutex as AsyncMutex;

    #[test]
    fn signature_status_maps_to_package_manager_result() {
        use mark_apk_inspector::signature::{
            ApkSignatureAlgorithm, ApkSignatureScheme, ApkSignatureStatus, VerifiedApkSignature,
        };

        let verified = ApkSignatureStatus::Verified(VerifiedApkSignature {
            scheme: ApkSignatureScheme::V2,
            signer_certificate_sha256: "deadbeef".to_string(),
            algorithms: vec![ApkSignatureAlgorithm::RsaPkcs1Sha256],
        });
        match signature_verification_from_status(&verified) {
            SignatureVerification::Verified { verifier } => {
                assert!(verifier.verifier().contains("scheme=v2"));
                assert!(verifier.verifier().contains("signer=deadbeef"));
            }
            other => panic!("expected Verified, got {other:?}"),
        }

        assert!(matches!(
            signature_verification_from_status(&ApkSignatureStatus::Invalid("bad".to_string())),
            SignatureVerification::Invalid(_)
        ));
        assert!(matches!(
            signature_verification_from_status(&ApkSignatureStatus::Unsigned),
            SignatureVerification::Unsupported
        ));
        assert!(matches!(
            signature_verification_from_status(&ApkSignatureStatus::Unsupported(
                "v3.1".to_string()
            )),
            SignatureVerification::Unsupported
        ));
    }

    struct FakeState {
        installed: HashMap<String, i64>,
        inspections: HashMap<PathBuf, ApkInspection>,
        fail_install: bool,
        fail_uninstall: bool,
        uninstall_removes: bool,
        confirm_installs: bool,
        /// Packages the fake package manager reports as installed but with an
        /// unknown version code.
        unknown_versions: std::collections::HashSet<String>,
        /// Simulate a package manager that installs but cannot report a
        /// version code afterwards.
        suppress_version_after_install: bool,
        /// One-shot gate that blocks the next install call after it is
        /// entered, for deterministic cancellation tests.
        install_gate: Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>,
        /// Number of install calls received (including blocked ones).
        install_calls: usize,
    }

    impl Default for FakeState {
        fn default() -> Self {
            Self {
                installed: HashMap::new(),
                inspections: HashMap::new(),
                fail_install: false,
                fail_uninstall: false,
                uninstall_removes: true,
                confirm_installs: true,
                unknown_versions: std::collections::HashSet::new(),
                suppress_version_after_install: false,
                install_gate: None,
                install_calls: 0,
            }
        }
    }

    struct FakeBackend {
        state: AsyncMutex<FakeState>,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                state: AsyncMutex::new(FakeState::default()),
            }
        }

        async fn register_apk(&self, path: &Path, inspection: ApkInspection) {
            self.state
                .lock()
                .await
                .inspections
                .insert(path.to_path_buf(), inspection);
        }

        async fn set_fail_install(&self, value: bool) {
            self.state.lock().await.fail_install = value;
        }

        async fn set_fail_uninstall(&self, value: bool) {
            self.state.lock().await.fail_uninstall = value;
        }

        async fn set_uninstall_removes(&self, value: bool) {
            self.state.lock().await.uninstall_removes = value;
        }

        async fn set_confirm_installs(&self, value: bool) {
            self.state.lock().await.confirm_installs = value;
        }

        async fn mark_installed(&self, package: &str, version_code: i64) {
            self.state
                .lock()
                .await
                .installed
                .insert(package.to_string(), version_code);
        }

        async fn force_remove(&self, package: &str) {
            self.state.lock().await.installed.remove(package);
        }

        async fn mark_version_unknown(&self, package: &str) {
            self.state
                .lock()
                .await
                .unknown_versions
                .insert(package.to_string());
        }

        async fn set_suppress_version_after_install(&self, value: bool) {
            self.state.lock().await.suppress_version_after_install = value;
        }

        async fn block_next_install(&self) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
            let entered = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            self.state.lock().await.install_gate = Some((entered.clone(), release.clone()));
            (entered, release)
        }

        async fn install_calls(&self) -> usize {
            self.state.lock().await.install_calls
        }
    }

    #[async_trait]
    impl PackageBackend for FakeBackend {
        async fn inspect(&self, apk_path: &Path) -> PackageManagerResult<ApkInspection> {
            self.state
                .lock()
                .await
                .inspections
                .get(apk_path)
                .cloned()
                .ok_or_else(|| {
                    PackageManagerError::InvalidPackage(format!(
                        "no fake inspection registered for {}",
                        apk_path.display()
                    ))
                })
        }

        async fn install(
            &self,
            _authorization: &TransactionAuthorization,
            apk_path: &Path,
            inspected_sha256: &str,
            approved_permissions: &[String],
        ) -> PackageManagerResult<PackageInfo> {
            // Take the one-shot gate without holding the state lock across the
            // await, so the test can still inspect state while the install is
            // blocked.
            let gate = {
                let mut state = self.state.lock().await;
                if state.fail_install {
                    return Err(PackageManagerError::InstallationFailed(
                        "injected install failure".to_string(),
                    ));
                }
                state.install_calls += 1;
                state.install_gate.take()
            };
            if let Some((entered, release)) = gate {
                entered.notify_one();
                release.notified().await;
            }

            let mut state = self.state.lock().await;
            let inspection = state.inspections.get(apk_path).cloned().ok_or_else(|| {
                PackageManagerError::InvalidPackage(format!(
                    "no fake inspection registered for {}",
                    apk_path.display()
                ))
            })?;
            if inspection.sha256 != inspected_sha256 {
                return Err(PackageManagerError::ChecksumMismatch {
                    package: inspection.package_name,
                    expected: inspected_sha256.to_string(),
                    actual: inspection.sha256,
                });
            }
            if !permission_review_matches(&inspection.requested_permissions, approved_permissions) {
                return Err(PackageManagerError::PermissionDenied(
                    "injected permission review mismatch".to_string(),
                ));
            }

            let version_code = inspection.version_code.unwrap_or(0);
            state
                .installed
                .insert(inspection.package_name.clone(), version_code);
            // A successful install refreshes the fake package manager's
            // version knowledge.
            state.unknown_versions.remove(&inspection.package_name);
            if state.suppress_version_after_install {
                state
                    .unknown_versions
                    .insert(inspection.package_name.clone());
            }
            Ok(fake_package_info(&inspection))
        }

        async fn uninstall(
            &self,
            _authorization: &TransactionAuthorization,
            package_id: &str,
        ) -> PackageManagerResult<()> {
            let mut state = self.state.lock().await;
            if state.fail_uninstall {
                return Err(PackageManagerError::RemovalFailed(
                    "injected uninstall failure".to_string(),
                ));
            }
            if state.uninstall_removes {
                state.installed.remove(package_id);
            }
            Ok(())
        }

        async fn is_installed(&self, package_id: &str) -> PackageManagerResult<bool> {
            let state = self.state.lock().await;
            Ok(state.confirm_installs && state.installed.contains_key(package_id))
        }

        async fn installed_version_code(
            &self,
            package_id: &str,
        ) -> PackageManagerResult<Option<i64>> {
            let state = self.state.lock().await;
            if state.unknown_versions.contains(package_id) {
                return Ok(None);
            }
            Ok(state.installed.get(package_id).copied())
        }
    }

    fn fake_package_info(inspection: &ApkInspection) -> PackageInfo {
        PackageInfo {
            id: inspection.package_name.clone(),
            name: inspection
                .label
                .clone()
                .unwrap_or_else(|| inspection.package_name.clone()),
            version: inspection.version_name.clone().unwrap_or_default(),
            version_code: inspection
                .version_code
                .and_then(|value| i32::try_from(value).ok()),
            android_metadata: Some(AndroidPackageMetadata {
                application_label: inspection.label.clone(),
                version_name: inspection.version_name.clone(),
                version_code: inspection
                    .version_code
                    .and_then(|value| u64::try_from(value).ok()),
                min_sdk_version: inspection.min_sdk_version,
                target_sdk_version: inspection.target_sdk_version,
                requested_permissions: inspection.requested_permissions.clone(),
            }),
            installed: true,
            ..Default::default()
        }
    }

    fn inspection(package: &str, version_code: i64) -> ApkInspection {
        ApkInspection {
            package_name: package.to_string(),
            version_code: Some(version_code),
            version_name: Some(format!("1.{version_code}")),
            label: Some("Test App".to_string()),
            launcher_activity: Some("com.example.MainActivity".to_string()),
            min_sdk_version: Some(21),
            target_sdk_version: Some(35),
            requested_permissions: Vec::new(),
            supported_abis: Vec::new(),
            has_native_x86_64: false,
            has_native_arm64: false,
            needs_arm_translation: false,
            signature: SignatureVerification::Unsupported,
            signer_sha256: None,
            sha256: format!("sha-{package}-{version_code}"),
            size_bytes: 128,
        }
    }

    fn signed_inspection(package: &str, version_code: i64, signer_hex: &str) -> ApkInspection {
        let verifier = VerifiedSignature::for_tests(format!(
            "apk-v2/v3-webpki;scheme=v2;signer={signer_hex};algorithms=0x0103"
        ));
        let mut apk = inspection(package, version_code);
        apk.signature = SignatureVerification::Verified { verifier };
        apk.signer_sha256 = Some(signer_hex.to_string());
        apk
    }

    #[test]
    fn reviewed_apk_identity_rejects_replaced_or_malformed_metadata() {
        let signer = "c".repeat(64);
        let mut apk = signed_inspection("org.example.reader", 1, &signer);
        apk.sha256 = "a".repeat(64);
        assert!(
            validate_reviewed_identity(&apk, "org.example.reader", &"A".repeat(64), Some(&signer))
                .is_ok()
        );
        assert!(
            validate_reviewed_identity(&apk, "org.example.other", &"a".repeat(64), Some(&signer))
                .is_err()
        );
        assert!(
            validate_reviewed_identity(&apk, "org.example.reader", &"b".repeat(64), Some(&signer))
                .is_err()
        );
        assert!(
            validate_reviewed_identity(&apk, "org.example.reader", "not-a-digest", None).is_err()
        );
        assert!(
            validate_reviewed_identity(
                &apk,
                "org.example.reader",
                &"a".repeat(64),
                Some(&"d".repeat(64))
            )
            .is_err()
        );
        assert!(
            validate_reviewed_identity(
                &apk,
                "org.example.reader",
                &"a".repeat(64),
                Some("bad-signer")
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn update_enforces_signing_continuity_and_rejects_signer_mismatch() {
        let harness = harness(TransactionPolicy::default()).await;
        let signer_a = "1".repeat(64);
        let signer_b = "2".repeat(64);

        let v1_path = harness.path("signed-v1.apk");
        fs::write(&v1_path, b"signed v1").await.unwrap();
        harness
            .backend
            .register_apk(&v1_path, signed_inspection("com.example", 1, &signer_a))
            .await;

        let installed = harness
            .manager
            .install(&v1_path, &[])
            .await
            .expect("verified initial install");
        assert_eq!(
            installed.metadata.signer_sha256.as_deref(),
            Some(signer_a.as_str())
        );

        let v2_wrong_signer = harness.path("signed-v2-wrong.apk");
        fs::write(&v2_wrong_signer, b"signed v2 wrong")
            .await
            .unwrap();
        harness
            .backend
            .register_apk(
                &v2_wrong_signer,
                signed_inspection("com.example", 2, &signer_b),
            )
            .await;
        let mismatch = harness
            .manager
            .update(&v2_wrong_signer, &[])
            .await
            .expect_err("different signer must be rejected on update");
        assert!(matches!(
            mismatch,
            PackageManagerError::VerificationFailed(_)
        ));

        let v2_same_signer = harness.path("signed-v2-same.apk");
        fs::write(&v2_same_signer, b"signed v2 same").await.unwrap();
        harness
            .backend
            .register_apk(
                &v2_same_signer,
                signed_inspection("com.example", 2, &signer_a),
            )
            .await;
        let updated = harness
            .manager
            .update(&v2_same_signer, &[])
            .await
            .expect("matching signer update succeeds");
        assert_eq!(updated.metadata.version_code, 2);
        assert_eq!(
            updated.metadata.signer_sha256.as_deref(),
            Some(signer_a.as_str())
        );
    }

    #[tokio::test]
    async fn update_fails_closed_when_installed_signer_is_unknown_under_strict_policy() {
        let harness = harness(TransactionPolicy::default()).await;
        let unsigned = inspection("com.example", 1);
        let metadata = unsigned.to_app_metadata();
        let config = AppConfig {
            app_id: AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            ),
            metadata: metadata.clone(),
            ..Default::default()
        };
        harness
            .registry
            .commit_fresh_install(metadata, config, None)
            .await
            .unwrap();
        harness.backend.mark_installed("com.example", 1).await;

        let v2_path = harness.path("signed-v2.apk");
        fs::write(&v2_path, b"signed v2").await.unwrap();
        harness
            .backend
            .register_apk(
                &v2_path,
                signed_inspection("com.example", 2, &"a".repeat(64)),
            )
            .await;

        let error = harness
            .manager
            .update(&v2_path, &[])
            .await
            .expect_err("unknown installed signer must fail closed under strict policy");
        assert!(matches!(error, PackageManagerError::VerificationFailed(_)));
    }

    fn permissive() -> TransactionPolicy {
        TransactionPolicy::allowing_unverified_signatures()
    }

    struct Harness {
        root: PathBuf,
        _dir: TempDir,
        manager: Arc<PackageTransactionManager>,
        backend: Arc<FakeBackend>,
        registry: Arc<AppRegistry>,
    }

    impl Harness {
        fn path(&self, name: &str) -> PathBuf {
            self.root.join(name)
        }
    }

    /// Count published journal files (`.json`), ignoring temporary files.
    fn journal_count(harness: &Harness) -> usize {
        std::fs::read_dir(harness.manager.journal_dir())
            .expect("journal dir")
            .filter(|entry| {
                entry
                    .as_ref()
                    .map(|entry| {
                        entry.path().extension().and_then(|ext| ext.to_str()) == Some("json")
                    })
                    .unwrap_or(false)
            })
            .count()
    }

    async fn harness(policy: TransactionPolicy) -> Harness {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        let registry = Arc::new(
            AppRegistry::new(root.join("registry"))
                .await
                .expect("registry"),
        );
        let backend = Arc::new(FakeBackend::new());
        let apk = root.join("app.apk");
        fs::write(&apk, b"fake apk").await.expect("write apk");
        backend
            .register_apk(&apk, inspection("com.example", 1))
            .await;
        let manager = Arc::new(PackageTransactionManager::new(
            backend.clone(),
            registry.clone(),
            root.join("journal"),
            policy,
        ));

        Harness {
            root,
            _dir: dir,
            manager,
            backend,
            registry,
        }
    }

    async fn add_apk(harness: &Harness, name: &str, version_code: i64) -> PathBuf {
        let path = harness.path(name);
        fs::write(&path, b"fake apk").await.expect("write apk");
        harness
            .backend
            .register_apk(&path, inspection("com.example", version_code))
            .await;
        path
    }

    async fn add_apk_with_unknown_version(harness: &Harness, name: &str) -> PathBuf {
        let path = harness.path(name);
        fs::write(&path, b"fake apk").await.expect("write apk");
        let mut unknown = inspection("com.example", 0);
        unknown.version_code = None;
        harness.backend.register_apk(&path, unknown).await;
        path
    }

    #[tokio::test]
    async fn install_commits_registry_only_after_package_manager_confirmation() {
        let harness = harness(permissive()).await;
        let app = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");

        assert_eq!(app.metadata.package_name, "com.example");
        assert!(matches!(app.install_state, InstallState::Installed));
        assert!(harness.backend.is_installed("com.example").await.unwrap());
        assert_eq!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .expect("registry entry")
                .install_state,
            InstallState::Installed
        );
        assert_eq!(
            std::fs::read_dir(harness.manager.journal_dir())
                .expect("journal dir")
                .count(),
            0
        );
    }

    #[tokio::test]
    async fn install_fails_closed_when_signature_verification_is_unsupported() {
        let harness = harness(TransactionPolicy::default()).await;
        let error = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("unverified install must fail closed");

        assert!(matches!(error, PackageManagerError::VerificationFailed(_)));
        assert!(!harness.backend.is_installed("com.example").await.unwrap());
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn install_failure_leaves_no_installed_registry_entry() {
        let harness = harness(permissive()).await;
        harness.backend.set_fail_install(true).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("injected failure");

        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn install_fails_when_package_manager_does_not_confirm_the_package() {
        let harness = harness(permissive()).await;
        harness.backend.set_confirm_installs(false).await;
        let error = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("unconfirmed install must fail");

        assert!(matches!(
            error,
            PackageManagerError::InstallationFailed(_) | PackageManagerError::TransactionFailed(_)
        ));
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn registry_conflict_after_install_retains_the_journal() {
        let harness = harness(permissive()).await;
        // Inconsistent pre-state: the registry claims the package is installed
        // while the package manager reports it absent. The transaction must not
        // overwrite that entry, and it must not silently drop the journal.
        let metadata = inspection("com.example", 1).to_app_metadata();
        let config = AppConfig {
            app_id: AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            ),
            metadata: metadata.clone(),
            ..Default::default()
        };
        harness
            .registry
            .commit_fresh_install(metadata, config, None)
            .await
            .expect("seed registry entry");

        let error = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("registry conflict must fail");

        assert!(matches!(error, PackageManagerError::TransactionFailed(_)));
        assert_eq!(
            std::fs::read_dir(harness.manager.journal_dir())
                .expect("journal dir")
                .count(),
            1,
            "the unresolved transaction must be retained for recovery"
        );
    }

    #[tokio::test]
    async fn duplicate_install_does_not_overwrite_existing_handle() {
        let harness = harness(permissive()).await;
        let first = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("first install");
        let error = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("duplicate install must fail");

        assert!(matches!(
            error,
            PackageManagerError::PackageAlreadyInstalled(_)
        ));
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(first.app_id, current.app_id);
        assert_eq!(current.metadata.version_code, 1);
    }

    #[tokio::test]
    async fn update_commits_new_version_after_confirmation() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let update = add_apk(&harness, "update.apk", 2).await;

        let app = harness.manager.update(&update, &[]).await.expect("update");

        assert_eq!(app.metadata.version_code, 2);
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            Some(2)
        );
    }

    #[tokio::test]
    async fn update_rejects_downgrade_and_preserves_installed_version() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let downgrade = add_apk(&harness, "downgrade.apk", 0).await;

        let error = harness
            .manager
            .update(&downgrade, &[])
            .await
            .expect_err("downgrade must be rejected");

        assert!(matches!(error, PackageManagerError::DowngradeNotAllowed(_)));
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.metadata.version_code, 1);
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            Some(1)
        );
    }

    #[tokio::test]
    async fn failed_update_restores_previous_registry_snapshot() {
        let harness = harness(permissive()).await;
        let installed = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let update = add_apk(&harness, "update.apk", 2).await;
        harness.backend.set_fail_install(true).await;

        let error = harness
            .manager
            .update(&update, &[])
            .await
            .expect_err("injected update failure");

        assert!(matches!(
            error,
            PackageManagerError::InstallationFailed(_) | PackageManagerError::TransactionFailed(_)
        ));
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.app_id, installed.app_id);
        assert_eq!(current.install_state, InstallState::Installed);
        assert_eq!(current.metadata.version_code, 1);
        assert_eq!(current.apk_path, installed.apk_path);
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            Some(1)
        );
    }

    #[tokio::test]
    async fn failed_uninstall_keeps_registry_installed() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        harness.backend.set_fail_uninstall(true).await;

        harness
            .manager
            .uninstall("com.example")
            .await
            .expect_err("injected uninstall failure");

        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.install_state, InstallState::Installed);
        assert!(harness.backend.is_installed("com.example").await.unwrap());
    }

    #[tokio::test]
    async fn uninstall_that_does_not_remove_the_package_restores_registry() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        harness.backend.set_uninstall_removes(false).await;

        let error = harness
            .manager
            .uninstall("com.example")
            .await
            .expect_err("uninstall must detect the package is still present");

        assert!(matches!(error, PackageManagerError::RemovalFailed(_)));
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.install_state, InstallState::Installed);
    }

    #[tokio::test]
    async fn successful_uninstall_removes_registry_entry() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");

        let outcome = harness
            .manager
            .uninstall("com.example")
            .await
            .expect("uninstall");

        assert!(outcome.package_removed);
        assert!(outcome.registry_removed);
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
        assert!(!harness.backend.is_installed("com.example").await.unwrap());
    }

    #[tokio::test]
    async fn uninstall_reconciles_when_package_is_already_absent() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        harness.backend.force_remove("com.example").await;

        let outcome = harness
            .manager
            .uninstall("com.example")
            .await
            .expect("reconcile uninstall");

        assert!(!outcome.package_removed);
        assert!(outcome.registry_removed);
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn concurrent_installs_are_serialized_and_second_is_rejected() {
        let harness = harness(permissive()).await;
        // Bind the path once: `Harness::path` returns an owned `PathBuf`, and
        // borrowing a temporary inside a stored future would outlive it.
        let apk = harness.path("app.apk");
        let first = harness.manager.install(&apk, &[]);
        let second = harness.manager.install(&apk, &[]);
        let (first, second) = tokio::join!(first, second);

        let successes = (first.is_ok() as usize) + (second.is_ok() as usize);
        assert_eq!(successes, 1, "exactly one concurrent install may succeed");
        let rejected = [first, second]
            .iter()
            .any(|result| matches!(result, Err(PackageManagerError::PackageAlreadyInstalled(_))));
        assert!(rejected, "the losing install must be rejected explicitly");
    }

    #[tokio::test]
    async fn recovery_commits_an_install_the_package_manager_confirmed() {
        let harness = harness(permissive()).await;
        let metadata = inspection("com.example", 1).to_app_metadata();
        let config = AppConfig {
            app_id: AppId::new(
                metadata.package_name.clone(),
                metadata.activity_name.clone(),
            ),
            metadata: metadata.clone(),
            ..Default::default()
        };
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Install,
            package_name: "com.example".to_string(),
            previous: None,
            pending_metadata: Some(metadata),
            pending_config: Some(config),
            apk_path: Some(harness.path("app.apk")),
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");
        harness.backend.mark_installed("com.example", 1).await;

        let report = harness.manager.recover().await.expect("recovery");

        assert!(report.is_complete(), "{report:?}");
        let app = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(app.install_state, InstallState::Installed);
        assert_eq!(app.metadata.version_code, 1);
    }

    #[tokio::test]
    async fn recovery_removes_installed_state_when_the_package_is_absent() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Install,
            package_name: "com.example".to_string(),
            previous: None,
            pending_metadata: None,
            pending_config: None,
            apk_path: None,
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");
        harness.backend.force_remove("com.example").await;

        let report = harness.manager.recover().await.expect("recovery");

        assert!(report.is_complete(), "{report:?}");
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none(),
            "a confirmed-absent package must not remain installed"
        );
    }

    #[tokio::test]
    async fn recovery_restores_previous_version_after_interrupted_update() {
        let harness = harness(permissive()).await;
        let installed = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let pending = inspection("com.example", 2).to_app_metadata();
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Update,
            package_name: "com.example".to_string(),
            previous: Some(installed.clone()),
            pending_metadata: Some(pending),
            pending_config: Some(installed.config.clone()),
            apk_path: Some(harness.path("update.apk")),
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");
        harness
            .registry
            .mark_updating(&installed.app_id)
            .await
            .expect("mark updating");

        let report = harness.manager.recover().await.expect("recovery");

        assert!(report.is_complete(), "{report:?}");
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.install_state, InstallState::Installed);
        assert_eq!(current.metadata.version_code, 1);
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            Some(1)
        );
    }

    #[tokio::test]
    async fn recovery_reports_an_unresolvable_update_instead_of_guessing() {
        let harness = harness(permissive()).await;
        let installed = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let pending = inspection("com.example", 2).to_app_metadata();
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Update,
            package_name: "com.example".to_string(),
            previous: Some(installed.clone()),
            pending_metadata: Some(pending),
            pending_config: Some(installed.config.clone()),
            apk_path: None,
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");
        harness.backend.mark_installed("com.example", 99).await;

        let report = harness.manager.recover().await.expect("recovery");

        assert!(!report.is_complete());
        assert_eq!(report.unresolved.len(), 1);
        assert_eq!(
            std::fs::read_dir(harness.manager.journal_dir())
                .expect("journal dir")
                .count(),
            1,
            "unresolved journals must be retained"
        );
    }

    #[tokio::test]
    async fn recovery_reconciles_an_interrupted_uninstall() {
        let harness = harness(permissive()).await;
        let installed = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Uninstall,
            package_name: "com.example".to_string(),
            previous: Some(installed.clone()),
            pending_metadata: None,
            pending_config: None,
            apk_path: installed.apk_path.clone(),
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");
        harness
            .registry
            .mark_uninstalling(&installed.app_id)
            .await
            .expect("mark uninstalling");
        harness.backend.force_remove("com.example").await;

        let report = harness.manager.recover().await.expect("recovery");

        assert!(report.is_complete(), "{report:?}");
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn pending_unresolved_journal_blocks_a_new_install() {
        let harness = harness(permissive()).await;
        let installed = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let pending = inspection("com.example", 2).to_app_metadata();
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Update,
            package_name: "com.example".to_string(),
            previous: Some(installed.clone()),
            pending_metadata: Some(pending),
            pending_config: Some(installed.config.clone()),
            apk_path: None,
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");
        // Neither the previous (1) nor the pending (2) version matches 99, so
        // recovery must leave the journal unresolved.
        harness.backend.mark_installed("com.example", 99).await;

        let error = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("an unresolved journal must block a new operation");

        assert!(matches!(error, PackageManagerError::TransactionFailed(_)));
        assert_eq!(
            std::fs::read_dir(harness.manager.journal_dir())
                .expect("journal dir")
                .count(),
            1,
            "the unresolved journal must be retained"
        );
    }

    #[tokio::test]
    async fn resolvable_pending_journal_is_cleared_before_a_new_install() {
        let harness = harness(permissive()).await;
        // An interrupted uninstall for a package that is already absent is
        // resolvable without touching the package manager.
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Uninstall,
            package_name: "com.example".to_string(),
            previous: None,
            pending_metadata: None,
            pending_config: None,
            apk_path: None,
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");

        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install after resolving the stale journal");

        assert_eq!(
            std::fs::read_dir(harness.manager.journal_dir())
                .expect("journal dir")
                .count(),
            0,
            "both the stale and the new journal must be removed"
        );
    }

    #[tokio::test]
    async fn recovery_restores_snapshot_when_both_version_codes_are_unknown() {
        let harness = harness(permissive()).await;
        let unknown = add_apk_with_unknown_version(&harness, "unknown.apk").await;
        let installed = harness
            .manager
            .install(&unknown, &[])
            .await
            .expect("install with unknown version");
        assert_eq!(installed.metadata.version_code, 0);

        let pending = inspection("com.example", 0).to_app_metadata();
        let journal = JournalEntry {
            transaction_id: Uuid::new_v4(),
            operation: TransactionOperation::Update,
            package_name: "com.example".to_string(),
            previous: Some(installed.clone()),
            pending_metadata: Some(pending),
            pending_config: Some(installed.config.clone()),
            apk_path: Some(unknown),
            created_at: SystemTime::now(),
        };
        harness
            .manager
            .write_journal(&journal)
            .await
            .expect("journal");

        let report = harness.manager.recover().await.expect("recovery");

        assert!(report.is_complete(), "{report:?}");
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.install_state, InstallState::Installed);
        assert_eq!(current.metadata.version_code, 0);
    }

    #[tokio::test]
    async fn verify_detects_registry_and_package_manager_disagreement() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        assert!(
            harness
                .manager
                .verify("com.example")
                .await
                .expect("verify")
                .consistent
        );

        harness.backend.force_remove("com.example").await;
        let report = harness.manager.verify("com.example").await.expect("verify");
        assert!(!report.consistent);
        assert!(report.registry_installed);
        assert!(!report.package_manager_installed);

        let reconciliation = harness
            .manager
            .reconcile("com.example")
            .await
            .expect("reconcile");
        assert!(reconciliation.changed);
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn update_fails_closed_when_installed_version_is_unknown() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        harness.backend.mark_version_unknown("com.example").await;
        let update = add_apk(&harness, "update.apk", 2).await;

        let error = harness
            .manager
            .update(&update, &[])
            .await
            .expect_err("unknown installed version must fail closed");

        assert!(matches!(error, PackageManagerError::DowngradeNotAllowed(_)));
        let current = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("registry entry");
        assert_eq!(current.metadata.version_code, 1);
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn update_fails_closed_when_candidate_version_is_unknown() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let unknown = add_apk_with_unknown_version(&harness, "unknown.apk").await;

        let error = harness
            .manager
            .update(&unknown, &[])
            .await
            .expect_err("unknown candidate version must fail closed");

        assert!(matches!(error, PackageManagerError::DowngradeNotAllowed(_)));
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            Some(1)
        );
    }

    #[tokio::test]
    async fn update_with_unknown_versions_requires_explicit_downgrade_opt_in() {
        let harness = harness(TransactionPolicy {
            require_verified_signature: false,
            allow_downgrade: true,
        })
        .await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        harness.backend.mark_version_unknown("com.example").await;
        let update = add_apk(&harness, "update.apk", 2).await;

        harness
            .manager
            .update(&update, &[])
            .await
            .expect("explicit downgrade opt-in accepts unknown versions");
    }

    #[tokio::test]
    async fn install_fails_closed_when_package_manager_cannot_confirm_version() {
        let harness = harness(permissive()).await;
        harness
            .backend
            .set_suppress_version_after_install(true)
            .await;

        let error = harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect_err("unconfirmable version must fail closed");

        assert!(matches!(error, PackageManagerError::TransactionFailed(_)));
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none(),
            "no Installed registry entry may be committed without version confirmation"
        );
        assert_eq!(
            std::fs::read_dir(harness.manager.journal_dir())
                .expect("journal dir")
                .count(),
            1,
            "the journal must be retained because the package manager reports the package present"
        );
    }

    #[tokio::test]
    async fn production_backend_rejects_install_token_for_another_digest() {
        let installer =
            crate::apk_installer::ApkInstaller::new(PathBuf::new(), PathBuf::new(), PathBuf::new());
        let token = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.example".to_string(),
            Some("authorized-digest".to_string()),
            Uuid::new_v4(),
        );

        let error = installer
            .install(&token, Path::new("/nonexistent.apk"), "other-digest", &[])
            .await
            .expect_err("token digest mismatch must be rejected");

        assert!(matches!(error, PackageManagerError::PermissionDenied(_)));
        assert!(error.to_string().contains("inspected APK digest"));
    }

    #[tokio::test]
    async fn production_backend_rejects_uninstall_operation_for_install() {
        let installer =
            crate::apk_installer::ApkInstaller::new(PathBuf::new(), PathBuf::new(), PathBuf::new());
        let token = TransactionAuthorization::new(
            TransactionOperation::Uninstall,
            "com.example".to_string(),
            None,
            Uuid::new_v4(),
        );

        let error = installer
            .install(&token, Path::new("/nonexistent.apk"), "digest", &[])
            .await
            .expect_err("uninstall token must not authorize an install");

        assert!(matches!(error, PackageManagerError::PermissionDenied(_)));
        assert!(error.to_string().contains("does not permit an install"));
    }

    #[tokio::test]
    async fn production_backend_rejects_token_for_a_different_uninstall_package() {
        let installer =
            crate::apk_installer::ApkInstaller::new(PathBuf::new(), PathBuf::new(), PathBuf::new());
        let token = TransactionAuthorization::new(
            TransactionOperation::Uninstall,
            "com.example".to_string(),
            None,
            Uuid::new_v4(),
        );

        let error = installer
            .uninstall(&token, "com.other")
            .await
            .expect_err("token package mismatch must be rejected");

        assert!(matches!(error, PackageManagerError::PermissionDenied(_)));
        assert!(error.to_string().contains("minted for"));
    }

    #[tokio::test]
    async fn production_backend_accepts_matching_uninstall_token_then_fails_closed_without_container()
     {
        let installer =
            crate::apk_installer::ApkInstaller::new(PathBuf::new(), PathBuf::new(), PathBuf::new());
        let token = TransactionAuthorization::new(
            TransactionOperation::Uninstall,
            "com.example".to_string(),
            None,
            Uuid::new_v4(),
        );

        let error = installer
            .uninstall(&token, "com.example")
            .await
            .expect_err("no container is configured");

        assert!(matches!(error, PackageManagerError::PermissionDenied(_)));
        assert!(
            error
                .to_string()
                .contains("no container configured for APK removal"),
            "unexpected error: {error}"
        );
    }

    #[tokio::test]
    async fn cancelled_install_retains_journal_and_recovers_to_absent() {
        let harness = harness(permissive()).await;
        let (entered, _release) = harness.backend.block_next_install().await;
        let manager = Arc::clone(&harness.manager);
        let apk = harness.path("app.apk");
        let task = tokio::spawn(async move { manager.install(&apk, &[]).await });

        entered.notified().await;
        assert_eq!(
            journal_count(&harness),
            1,
            "the journal must be published before the backend install starts"
        );

        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        // Cancellation must not delete the journal or claim an install.
        assert_eq!(
            journal_count(&harness),
            1,
            "cancellation before the backend mutation must retain the journal"
        );
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none()
        );

        let report = harness.manager.recover().await.expect("recover");
        assert!(report.is_complete(), "{report:?}");
        assert_eq!(journal_count(&harness), 0);
        assert!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .is_none(),
            "recovery must not invent an install that never happened"
        );
    }

    #[tokio::test]
    async fn cancelled_install_recovery_commits_a_late_package_manager_success() {
        let harness = harness(permissive()).await;
        let (entered, _release) = harness.backend.block_next_install().await;
        let manager = Arc::clone(&harness.manager);
        let apk = harness.path("app.apk");
        let task = tokio::spawn(async move { manager.install(&apk, &[]).await });

        entered.notified().await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(journal_count(&harness), 1);

        // Simulate the package manager completing the install after the
        // coordinator was cancelled (a late external success).
        harness.backend.mark_installed("com.example", 1).await;

        let report = harness.manager.recover().await.expect("recover");
        assert!(report.is_complete(), "{report:?}");
        assert_eq!(journal_count(&harness), 0);
        let app = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("recovered registry entry");
        assert_eq!(app.install_state, InstallState::Installed);
        assert_eq!(
            harness.backend.install_calls().await,
            1,
            "recovery must commit from the journal, not re-run the install"
        );
    }

    #[tokio::test]
    async fn cancelled_update_retains_journal_and_restores_previous_snapshot() {
        let harness = harness(permissive()).await;
        harness
            .manager
            .install(&harness.path("app.apk"), &[])
            .await
            .expect("install");
        let update = add_apk(&harness, "update.apk", 2).await;

        let (entered, _release) = harness.backend.block_next_install().await;
        let manager = Arc::clone(&harness.manager);
        let task = tokio::spawn(async move { manager.update(&update, &[]).await });

        entered.notified().await;
        assert_eq!(journal_count(&harness), 1);
        assert_eq!(
            harness
                .registry
                .get_by_package("com.example")
                .await
                .expect("registry entry")
                .install_state,
            InstallState::Updating
        );

        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(
            journal_count(&harness),
            1,
            "cancellation before the backend mutation must retain the journal"
        );

        let report = harness.manager.recover().await.expect("recover");
        assert!(report.is_complete(), "{report:?}");
        assert_eq!(journal_count(&harness), 0);
        let app = harness
            .registry
            .get_by_package("com.example")
            .await
            .expect("restored registry entry");
        assert_eq!(app.install_state, InstallState::Installed);
        assert_eq!(app.metadata.version_code, 1);
        assert_eq!(
            harness
                .backend
                .installed_version_code("com.example")
                .await
                .unwrap(),
            Some(1)
        );
    }

    #[tokio::test]
    async fn recovery_ignores_partial_journal_temp_files() {
        let harness = harness(permissive()).await;
        let journal_dir = harness.manager.journal_dir().to_path_buf();
        fs::create_dir_all(&journal_dir).await.expect("journal dir");
        let partial = journal_dir.join("orphan.json.tmp");
        fs::write(&partial, b"{ partial journal write")
            .await
            .expect("partial journal");

        let report = harness.manager.recover().await.expect("recover");

        assert!(report.is_complete(), "{report:?}");
        assert!(
            partial.exists(),
            "recovery must not interpret or delete an unpublished journal write"
        );
        assert_eq!(journal_count(&harness), 0);
    }

    #[tokio::test]
    async fn remove_journal_surfaces_non_not_found_cleanup_error() {
        let harness = harness(permissive()).await;
        let tx_id = Uuid::new_v4();
        let dir_collision = harness.manager.journal_path(tx_id);
        fs::create_dir_all(&dir_collision)
            .await
            .expect("create directory where journal file is expected");

        let err = harness
            .manager
            .remove_journal(tx_id)
            .await
            .expect_err("non-NotFound journal cleanup failure must not be swallowed");
        assert!(matches!(err, PackageManagerError::IoError(_)));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn write_journal_rejects_symlinked_temp_file() {
        let harness = harness(permissive()).await;
        harness.manager.ensure_journal_dir().await.unwrap();
        let tx_id = Uuid::new_v4();
        let decoy_dir = tempfile::tempdir().unwrap();
        let decoy = decoy_dir.path().join("decoy-journal.txt");
        fs::write(&decoy, b"keep-intact").await.unwrap();
        let temp_journal = harness
            .manager
            .journal_path(tx_id)
            .with_extension("json.tmp");
        std::os::unix::fs::symlink(&decoy, &temp_journal).unwrap();

        let entry = JournalEntry {
            transaction_id: tx_id,
            operation: TransactionOperation::Uninstall,
            package_name: "org.example.app".to_string(),
            previous: None,
            pending_metadata: None,
            pending_config: None,
            apk_path: None,
            created_at: SystemTime::now(),
        };
        let err = harness
            .manager
            .write_journal(&entry)
            .await
            .expect_err("symlinked journal temp file must fail closed");
        assert!(matches!(err, PackageManagerError::TransactionFailed(_)));
        assert_eq!(fs::read(&decoy).await.unwrap(), b"keep-intact");
    }

    #[test]
    fn apk_inspection_to_app_metadata_populates_32bit_and_64bit_abis() {
        let make = |abis: &[&str], has_x86_64: bool, has_arm64: bool, needs_arm: bool| {
            let mut apk = inspection("com.example.abi", 1);
            apk.supported_abis = abis.iter().map(|s| (*s).to_string()).collect();
            apk.has_native_x86_64 = has_x86_64;
            apk.has_native_arm64 = has_arm64;
            apk.needs_arm_translation = needs_arm;
            apk.to_app_metadata()
        };

        // ARM32-only (armeabi-v7a)
        let arm32_v7a = make(&["armeabi-v7a"], false, false, true);
        assert!(!arm32_v7a.supports_native_x86_64);
        assert!(!arm32_v7a.supports_native_x86);
        assert!(!arm32_v7a.supports_native_arm64);
        assert!(arm32_v7a.supports_native_arm32);
        assert!(arm32_v7a.requires_arm_translation);

        // ARM32-only (legacy armeabi)
        let arm32_legacy = make(&["armeabi"], false, false, true);
        assert!(!arm32_legacy.supports_native_x86_64);
        assert!(!arm32_legacy.supports_native_x86);
        assert!(!arm32_legacy.supports_native_arm64);
        assert!(arm32_legacy.supports_native_arm32);
        assert!(arm32_legacy.requires_arm_translation);

        // ARM64-only
        let arm64 = make(&["arm64-v8a"], false, true, true);
        assert!(!arm64.supports_native_x86_64);
        assert!(!arm64.supports_native_x86);
        assert!(arm64.supports_native_arm64);
        assert!(!arm64.supports_native_arm32);
        assert!(arm64.requires_arm_translation);

        // Dual-ARM (arm64-v8a + armeabi-v7a)
        let dual_arm = make(&["arm64-v8a", "armeabi-v7a"], false, true, true);
        assert!(!dual_arm.supports_native_x86_64);
        assert!(!dual_arm.supports_native_x86);
        assert!(dual_arm.supports_native_arm64);
        assert!(dual_arm.supports_native_arm32);
        assert!(dual_arm.requires_arm_translation);

        // x86-only
        let x86 = make(&["x86"], false, false, false);
        assert!(!x86.supports_native_x86_64);
        assert!(x86.supports_native_x86);
        assert!(!x86.supports_native_arm64);
        assert!(!x86.supports_native_arm32);
        assert!(!x86.requires_arm_translation);

        // x86_64-only
        let x86_64 = make(&["x86_64"], true, false, false);
        assert!(x86_64.supports_native_x86_64);
        assert!(!x86_64.supports_native_x86);
        assert!(!x86_64.supports_native_arm64);
        assert!(!x86_64.supports_native_arm32);
        assert!(!x86_64.requires_arm_translation);

        // ARM32 + x86 universal (native x86 avoids translation)
        let arm32_x86 = make(&["armeabi-v7a", "x86"], false, false, false);
        assert!(!arm32_x86.supports_native_x86_64);
        assert!(arm32_x86.supports_native_x86);
        assert!(!arm32_x86.supports_native_arm64);
        assert!(arm32_x86.supports_native_arm32);
        assert!(!arm32_x86.requires_arm_translation);

        // ARM64 + x86 (without x86_64): Android abilist prefers arm64-v8a over 32-bit x86
        let arm64_x86 = make(&["arm64-v8a", "x86"], false, true, true);
        assert!(!arm64_x86.supports_native_x86_64);
        assert!(arm64_x86.supports_native_x86);
        assert!(arm64_x86.supports_native_arm64);
        assert!(!arm64_x86.supports_native_arm32);
        assert!(arm64_x86.requires_arm_translation);

        // ARM64 + x86_64 universal (native x86_64 avoids translation)
        let arm64_x86_64 = make(&["arm64-v8a", "x86_64"], true, true, false);
        assert!(arm64_x86_64.supports_native_x86_64);
        assert!(!arm64_x86_64.supports_native_x86);
        assert!(arm64_x86_64.supports_native_arm64);
        assert!(!arm64_x86_64.supports_native_arm32);
        assert!(!arm64_x86_64.requires_arm_translation);

        // Pure-Java / Dalvik / ART (no native ABIs)
        let pure_java = make(&[], false, false, false);
        assert!(!pure_java.supports_native_x86_64);
        assert!(!pure_java.supports_native_x86);
        assert!(!pure_java.supports_native_arm64);
        assert!(!pure_java.supports_native_arm32);
        assert!(!pure_java.requires_arm_translation);
    }
}
