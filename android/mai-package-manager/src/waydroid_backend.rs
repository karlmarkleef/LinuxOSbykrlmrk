//! Waydroid Package Backend for MAI Package Manager
//!
//! This backend implements [`PackageBackend`] using the Waydroid Adapter,
//! delegating APK installation, removal, and inspection to Waydroid's CLI
//! instead of direct `lxc-attach` + `pm` commands.
//!
//! ## Design
//!
//! - APK inspection uses `mark-apk-inspector` (same as ApkInstaller)
//! - Installation uses `waydroid app install` via WaydroidAdapter
//! - Removal uses `waydroid app remove` via WaydroidAdapter
//! - Installed package state uses Android Package Manager queries via Waydroid
//! - All operations require Waydroid session to be running

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use mai_core::{AppConfig, AppId, AppMetadata, AppRegistry};
use mai_waydroid_adapter::WaydroidAdapterTrait;
use mai_waydroid_adapter::native_bridge::{NativeBridgeKind, detect_native_bridge_with_adapter};
use sha2::{Digest, Sha256};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};
use uuid::Uuid;

use super::{
    ApkInspection, PackageBackend, PackageInfo, PackageManagerError, PackageManagerResult,
    PackageSource, TransactionAuthorization, TransactionOperation,
};

use crate::apk_installer::{
    is_known_android_abi, parse_runtime_abis, parse_runtime_sdk, permission_review_matches,
    read_apk_file,
};
use crate::transaction::signature_verification_from_status;

/// Waydroid package backend using Waydroid Adapter
pub struct WaydroidPackageBackend {
    adapter: Arc<dyn WaydroidAdapterTrait>,
    cache_dir: PathBuf,
}

/// Owns the per-transaction staging directory and removes it when the
/// installation future succeeds, fails, or is cancelled.
struct StagingDirectory(PathBuf);

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            warn!(
                "could not remove private APK staging directory {}: {error}",
                self.0.display()
            );
        }
    }
}

struct StagedApk {
    path: PathBuf,
    _directory: StagingDirectory,
}

async fn stage_apk(cache_dir: &Path, bytes: &[u8]) -> std::io::Result<StagedApk> {
    if let Ok(meta) = fs::symlink_metadata(cache_dir).await
        && meta.file_type().is_symlink()
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "refusing to stage APK inside symlinked directory {}",
                cache_dir.display()
            ),
        ));
    }
    fs::create_dir_all(cache_dir).await?;
    let staging_dir = cache_dir.join(format!("mai-install-{}", Uuid::new_v4()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&staging_dir)?;
        std::fs::set_permissions(&staging_dir, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    fs::create_dir(&staging_dir).await?;
    let directory = StagingDirectory(staging_dir.clone());
    let staged_path = staging_dir.join("application.apk");

    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut file = options.open(&staged_path).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .await?;
    }
    file.write_all(bytes).await?;
    file.sync_all().await?;
    drop(file);

    Ok(StagedApk {
        path: staged_path,
        _directory: directory,
    })
}

fn architecture_for_inspection(inspection: &ApkInspection) -> super::Architecture {
    let has_x86_64 =
        inspection.has_native_x86_64 || inspection.supported_abis.iter().any(|abi| abi == "x86_64");
    let has_x86 = inspection.supported_abis.iter().any(|abi| abi == "x86");
    let has_arm64 = inspection.has_native_arm64
        || inspection
            .supported_abis
            .iter()
            .any(|abi| abi == "arm64-v8a");
    let has_arm32 = inspection
        .supported_abis
        .iter()
        .any(|abi| abi == "armeabi-v7a" || abi == "armeabi");

    match (has_x86_64, has_x86, has_arm64, has_arm32) {
        (true, false, false, false) => super::Architecture::X86_64,
        (false, true, false, false) => super::Architecture::X86,
        (false, false, true, false) => super::Architecture::Arm64,
        (false, false, false, true) => super::Architecture::ArmV7,
        _ => super::Architecture::Universal,
    }
}

fn is_arm_abi(abi: &str) -> bool {
    matches!(abi, "arm64-v8a" | "armeabi-v7a" | "armeabi")
}

impl WaydroidPackageBackend {
    /// Create a new Waydroid package backend
    pub fn new(adapter: Arc<dyn WaydroidAdapterTrait>, cache_dir: PathBuf) -> Self {
        Self { adapter, cache_dir }
    }

    /// Get the Waydroid adapter
    pub fn adapter(&self) -> &Arc<dyn WaydroidAdapterTrait> {
        &self.adapter
    }

    /// Verify Android runtime ABI and Native Bridge readiness before installation.
    async fn verify_runtime_abi_compat(
        &self,
        inspection: &ApkInspection,
        preferred_abi: Option<&str>,
    ) -> PackageManagerResult<()> {
        if let Some(abi) = preferred_abi {
            if !is_known_android_abi(abi) {
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "unsupported or invalid Android ABI override '{abi}'"
                )));
            }
            if !inspection.supported_abis.is_empty()
                && !inspection.supported_abis.iter().any(|a| a == abi)
            {
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "requested ABI '{abi}' is not present in APK ABIs {:?}",
                    inspection.supported_abis
                )));
            }
        }

        if inspection.supported_abis.is_empty() && preferred_abi.is_none() {
            return Ok(());
        }

        let abilist_prop = match self.adapter.get_prop("ro.product.cpu.abilist").await {
            Ok(Some(value)) if !value.trim().is_empty() => Some(value),
            Ok(_) => self
                .adapter
                .get_prop("ro.product.cpu.abi")
                .await
                .map_err(|error| {
                    PackageManagerError::UnsupportedArchitecture(format!(
                        "could not query Android runtime ABIs: {error}"
                    ))
                })?,
            Err(error) => {
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "could not query Android runtime ABIs: {error}"
                )));
            }
        };
        let runtime_abis = abilist_prop
            .as_deref()
            .map(|value| parse_runtime_abis(value.as_bytes()))
            .unwrap_or_default();
        if runtime_abis.is_empty() {
            return Err(PackageManagerError::UnsupportedArchitecture(
                "Android runtime reported no supported ABIs".to_string(),
            ));
        }
        if let Some(abi) = preferred_abi {
            if !runtime_abis.iter().any(|supported| supported == abi) {
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "requested ABI '{abi}' is incompatible with Android runtime ABIs {runtime_abis:?}"
                )));
            }
        } else if !inspection
            .supported_abis
            .iter()
            .any(|abi| runtime_abis.iter().any(|supported| supported == abi))
        {
            return Err(PackageManagerError::UnsupportedArchitecture(format!(
                "APK native ABIs {:?} are incompatible with Android runtime ABIs {:?}",
                inspection.supported_abis, runtime_abis
            )));
        }

        let runtime_matches_arm = inspection
            .supported_abis
            .iter()
            .any(|abi| is_arm_abi(abi) && runtime_abis.iter().any(|r| r == abi));
        let runtime_matches_native_x86 = inspection
            .supported_abis
            .iter()
            .any(|abi| !is_arm_abi(abi) && runtime_abis.iter().any(|r| r == abi));
        let needs_arm_check = preferred_abi.is_some_and(is_arm_abi)
            || (inspection.needs_arm_translation
                && (runtime_matches_arm || !runtime_matches_native_x86));
        if needs_arm_check {
            let bridge_status = detect_native_bridge_with_adapter(self.adapter.as_ref())
                .await
                .map_err(|error| {
                    PackageManagerError::UnsupportedArchitecture(format!(
                        "could not verify Android Native Bridge status: {error}"
                    ))
                })?;

            if bridge_status.bridge_kind == NativeBridgeKind::None {
                return Err(PackageManagerError::UnsupportedArchitecture(
                    "Android runtime advertises ARM ABIs in ro.product.cpu.abilist, but Native Bridge is not configured (ro.dalvik.vm.native.bridge unset)".to_string(),
                ));
            }

            let arm64_viable = match preferred_abi {
                Some("arm64-v8a") => bridge_status.arm64_ready(),
                Some(_) => false,
                None => {
                    inspection
                        .supported_abis
                        .iter()
                        .any(|abi| abi == "arm64-v8a")
                        && runtime_abis.iter().any(|abi| abi == "arm64-v8a")
                        && bridge_status.arm64_ready()
                }
            };
            let arm32_viable = match preferred_abi {
                Some("armeabi-v7a") | Some("armeabi") => bridge_status.arm32_ready(),
                Some(_) => false,
                None => {
                    inspection.supported_abis.iter().any(|abi| {
                        (abi == "armeabi-v7a" || abi == "armeabi")
                            && runtime_abis.iter().any(|runtime| runtime == abi)
                    }) && bridge_status.arm32_ready()
                }
            };

            if !arm64_viable && !arm32_viable {
                if !bridge_status.supports_arm32
                    && !inspection.has_native_arm64
                    && preferred_abi != Some("arm64-v8a")
                {
                    return Err(PackageManagerError::UnsupportedArchitecture(format!(
                        "APK requires 32-bit ARM translation ({:?}), but active Native Bridge ({:?}) is ARM64-only (arm64-v8a)",
                        inspection.supported_abis, bridge_status.bridge_kind
                    )));
                }
                return Err(PackageManagerError::UnsupportedArchitecture(format!(
                    "APK requires ARM translation ({:?}), but active Native Bridge ({:?}) is not ready (arm32_ready={}, arm64_ready={}, issues={:?})",
                    inspection.supported_abis,
                    bridge_status.bridge_kind,
                    bridge_status.arm32_ready(),
                    bridge_status.arm64_ready(),
                    bridge_status.issues
                )));
            }

            if !bridge_status.compatible_with_backend {
                warn!(
                    "Installing ARM APK with Native Bridge {:?} on Android {:?} despite compatibility warnings: {:?}",
                    bridge_status.bridge_kind, bridge_status.android_version, bridge_status.issues
                );
            }
        }

        Ok(())
    }

    /// Install an APK with an optional explicit ABI selection constraint.
    ///
    /// Note: Waydroid's `waydroid app install` CLI does not accept `--abi`, so
    /// when `preferred_abi` is specified on a multi-ABI APK whose selected ABI
    /// cannot be isolated, this validates compatibility against runtime ABIs
    /// and Native Bridge status before delegating to Waydroid.
    pub async fn install_apk_with_abi(
        &self,
        authorization: &TransactionAuthorization,
        apk_path: &Path,
        inspected_sha256: &str,
        approved_permissions: &[String],
        preferred_abi: Option<&str>,
    ) -> PackageManagerResult<PackageInfo> {
        self.install_inner(
            authorization,
            apk_path,
            inspected_sha256,
            approved_permissions,
            preferred_abi,
        )
        .await
    }

    async fn install_inner(
        &self,
        authorization: &TransactionAuthorization,
        apk_path: &Path,
        inspected_sha256: &str,
        approved_permissions: &[String],
        preferred_abi: Option<&str>,
    ) -> PackageManagerResult<PackageInfo> {
        // Validate authorization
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
        mark_apk_inspector::apk::validate_standalone_apk_path(apk_path)
            .map_err(|error| PackageManagerError::InvalidPackage(error.to_string()))?;

        // Read once (bounded), validate these exact bytes, then install a
        // private staged copy. Passing the caller's path to a subprocess after
        // validation would permit a path replacement between the check and
        // Waydroid's open (TOCTOU).
        let bytes = read_apk_file(apk_path).await?;
        let actual_sha256 = format!("{:x}", Sha256::digest(&bytes));
        if !actual_sha256.eq_ignore_ascii_case(inspected_sha256) {
            return Err(PackageManagerError::ChecksumMismatch {
                package: authorization.package_name().to_string(),
                expected: inspected_sha256.to_string(),
                actual: actual_sha256,
            });
        }
        let info = mark_apk_inspector::apk::inspect_apk(&bytes)
            .map_err(|error| PackageManagerError::InvalidPackage(error.to_string()))?;
        let signature = signature_verification_from_status(&info.signature);
        let signer_sha256 = signature.signer_sha256().map(str::to_owned);
        let inspection = ApkInspection {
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
            signature,
            signer_sha256,
            sha256: actual_sha256,
            size_bytes: bytes.len() as u64,
        };
        if authorization.package_name() != inspection.package_name {
            return Err(PackageManagerError::PermissionDenied(
                "authorization token is bound to a different package ID".to_string(),
            ));
        }

        // Verify permissions match
        if !permission_review_matches(&inspection.requested_permissions, approved_permissions) {
            return Err(PackageManagerError::PermissionDenied(
                "APK requested permissions require an explicit complete permission review"
                    .to_string(),
            ));
        }

        // Enforce Android runtime API compatibility (fail closed when unknown).
        if let Some(min_sdk) = inspection.min_sdk_version {
            let sdk_prop = self
                .adapter
                .get_prop("ro.build.version.sdk")
                .await
                .map_err(|error| {
                    PackageManagerError::InstallationFailed(format!(
                        "could not query Android runtime SDK level: {error}"
                    ))
                })?;
            let runtime_sdk = sdk_prop
                .as_deref()
                .and_then(|value| parse_runtime_sdk(value.as_bytes()))
                .ok_or_else(|| {
                    PackageManagerError::InstallationFailed(
                        "Android runtime returned an unknown SDK level (ro.build.version.sdk)"
                            .to_string(),
                    )
                })?;
            if min_sdk > runtime_sdk {
                return Err(PackageManagerError::InvalidPackage(format!(
                    "APK requires Android API {min_sdk}, but the Waydroid runtime supports API {runtime_sdk}"
                )));
            }
        }

        // Enforce native ABI and Native Bridge compatibility (fail closed when unavailable).
        self.verify_runtime_abi_compat(&inspection, preferred_abi)
            .await?;

        // Inspect and install the same bytes through a private staging path.
        // The RAII guard also removes the staged data if this future is
        // cancelled while Waydroid is running.
        let staged_apk = stage_apk(&self.cache_dir, &bytes)
            .await
            .map_err(PackageManagerError::IoError)?;
        let operation_result = self.adapter.install_apk(&staged_apk.path).await;
        let should_poll_pm = matches!(&operation_result, Ok(result) if result.success)
            || matches!(
                &operation_result,
                Err(mai_waydroid_adapter::error::WaydroidAdapterError::OperationUnconfirmed { .. })
            );
        let operation_error = match operation_result {
            Ok(result) if result.success => None,
            Ok(result) => Some(format!(
                "Waydroid install reported failure: {}",
                result.output
            )),
            Err(error) => Some(error.to_string()),
        };

        // The Android Package Manager query, not the Waydroid process result,
        // decides whether the operation completed. Allow a short bounded retry
        // window when Waydroid exited cleanly (including OperationUnconfirmed)
        // while PM is still indexing or committing an update's new versionCode.
        let max_attempts = if should_poll_pm { 24usize } else { 1usize };
        let mut installed = None;
        for attempt in 0..max_attempts {
            let found = self
                .adapter
                .query_installed_package(&inspection.package_name)
                .await
                .map_err(|query_error| {
                    PackageManagerError::TransactionFailed(format!(
                        "install operation result was {operation_error:?}; Android Package Manager state is unknown: {query_error}"
                    ))
                })?;
            let version_ready = match (&found, inspection.version_code) {
                (Some(pkg), Some(expected)) => pkg.version_code == Some(expected),
                (Some(_), None) => true,
                (None, _) => false,
            };
            installed = found;
            if version_ready {
                break;
            }
            if attempt + 1 < max_attempts {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
        let version_code = match installed {
            Some(package) if package.package_name == inspection.package_name => {
                if let (Some(expected), Some(actual)) =
                    (inspection.version_code, package.version_code)
                    && expected != actual
                {
                    return Err(PackageManagerError::VerificationFailed(format!(
                        "Android Package Manager reports version code {actual} for {}, expected {expected}",
                        inspection.package_name
                    )));
                }
                if let Some(expected) = inspection.version_code
                    && package.version_code.is_none()
                {
                    return Err(PackageManagerError::VerificationFailed(format!(
                        "Android Package Manager did not report a version code for {}; expected {expected}",
                        inspection.package_name
                    )));
                }
                package.version_code
            }
            Some(package) => {
                return Err(PackageManagerError::VerificationFailed(format!(
                    "Android Package Manager returned unexpected package {} while querying {}",
                    package.package_name, inspection.package_name
                )));
            }
            None => {
                return Err(PackageManagerError::InstallationFailed(format!(
                    "Android Package Manager confirms {} is absent after install request (operation result: {operation_error:?})",
                    inspection.package_name
                )));
            }
        };

        // Build PackageInfo
        let info = PackageInfo {
            id: inspection.package_name.clone(),
            name: inspection
                .label
                .clone()
                .unwrap_or_else(|| inspection.package_name.clone()),
            version: inspection.version_name.clone().unwrap_or_default(),
            version_code: version_code.and_then(|v| i32::try_from(v).ok()),
            description: "Installed from APK via Waydroid".to_string(),
            summary: "Installed from APK file via waydroid app install".to_string(),
            icon_url: None,
            developer: "Unknown".to_string(),
            developer_url: None,
            license: "Unknown".to_string(),
            size_bytes: inspection.size_bytes,
            installed_size: 0,
            update_available: false,
            latest_version: None,
            architecture: architecture_for_inspection(&inspection),
            min_sdk_version: inspection
                .min_sdk_version
                .and_then(|v| i32::try_from(v).ok()),
            target_sdk_version: inspection
                .target_sdk_version
                .and_then(|v| i32::try_from(v).ok()),
            permissions: Some(inspection.requested_permissions.clone()),
            android_metadata: Some(super::AndroidPackageMetadata {
                application_label: inspection.label,
                version_name: inspection.version_name,
                version_code: inspection.version_code.and_then(|v| u64::try_from(v).ok()),
                min_sdk_version: inspection.min_sdk_version,
                target_sdk_version: inspection.target_sdk_version,
                requested_permissions: inspection.requested_permissions,
            }),
            features: vec![],
            screenshots: vec![],
            rating: None,
            review_count: 0,
            installed: true,
            source: PackageSource::Local,
            installed_date: Some(std::time::SystemTime::now()),
            update_date: None,
            signature: inspection.signer_sha256.clone(),
            signatures: inspection.signer_sha256.into_iter().collect(),
            installed_path: None,
            apk_path: Some(apk_path.to_path_buf()),
        };

        info!(
            "Installed APK {} as package {} via Waydroid",
            apk_path.display(),
            info.id
        );
        Ok(info)
    }
}

#[async_trait]
impl PackageBackend for WaydroidPackageBackend {
    async fn inspect(&self, apk_path: &Path) -> PackageManagerResult<ApkInspection> {
        mark_apk_inspector::apk::validate_standalone_apk_path(apk_path)
            .map_err(|error| PackageManagerError::InvalidPackage(error.to_string()))?;
        let bytes = read_apk_file(apk_path).await?;

        // Inspect using mark-apk-inspector (same as ApkInstaller)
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
        self.install_inner(
            authorization,
            apk_path,
            inspected_sha256,
            approved_permissions,
            None,
        )
        .await
    }

    async fn uninstall(
        &self,
        authorization: &TransactionAuthorization,
        package_id: &str,
    ) -> PackageManagerResult<()> {
        // Validate authorization
        if !matches!(authorization.operation(), TransactionOperation::Uninstall) {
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

        let remove_result = self.adapter.remove_app(package_id).await;
        let should_poll_pm = remove_result.is_ok()
            || matches!(
                &remove_result,
                Err(mai_waydroid_adapter::error::WaydroidAdapterError::OperationUnconfirmed { .. })
            );
        let operation_error = remove_result.err().map(|error| error.to_string());
        let max_attempts = if should_poll_pm { 24usize } else { 1usize };

        let mut remaining = None;
        for attempt in 0..max_attempts {
            match self.adapter.query_installed_package(package_id).await {
                Ok(None) => {
                    remaining = None;
                    break;
                }
                Ok(Some(pkg)) => {
                    remaining = Some(pkg);
                    if attempt + 1 < max_attempts {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                }
                Err(query_error) => {
                    return Err(PackageManagerError::TransactionFailed(format!(
                        "Waydroid uninstall result was {operation_error:?}; Android Package Manager state is unknown: {query_error}"
                    )));
                }
            }
        }
        if remaining.is_some() {
            return Err(PackageManagerError::RemovalFailed(format!(
                "Android Package Manager still reports {package_id} installed (Waydroid result: {operation_error:?})"
            )));
        }

        info!("Removed package {} from Waydroid", package_id);
        Ok(())
    }

    async fn is_installed(&self, package_id: &str) -> PackageManagerResult<bool> {
        self.adapter
            .query_installed_package(package_id)
            .await
            .map(|opt| opt.is_some())
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))
    }

    async fn installed_version_code(&self, package_id: &str) -> PackageManagerResult<Option<i64>> {
        let package = self
            .adapter
            .query_installed_package(package_id)
            .await
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))?;

        Ok(package.and_then(|installed| installed.version_code))
    }

    async fn query_package_signer(&self, package_id: &str) -> PackageManagerResult<Option<String>> {
        self.adapter
            .query_package_signer(package_id)
            .await
            .map_err(|e| PackageManagerError::VerificationFailed(e.to_string()))
    }
}

/// Waydroid-specific methods on the package backend.
impl WaydroidPackageBackend {
    /// Synchronize the MAI Application Registry with Android Package Manager.
    ///
    /// Android Package Manager is the source of truth. This method queries
    /// Waydroid for installed applications and updates the registry cache
    /// atomically under a single file lock and single `fsync` commit:
    /// - PM-installed packages missing from the registry are added.
    /// - Registry entries absent from PM are removed after authoritative
    ///   confirmation.
    /// - Launcher activities are refreshed from PM's MAIN/LAUNCHER query.
    /// - Runtime availability is marked active for PM-confirmed packages.
    ///
    /// Unknown metadata (activity name, categories, etc.) is stored as unknown
    /// and never fabricated.
    pub async fn sync_registry_from_waydroid(
        &self,
        registry: &AppRegistry,
    ) -> PackageManagerResult<Vec<String>> {
        let installed_packages = self
            .adapter
            .list_installed_packages()
            .await
            .map_err(|e| PackageManagerError::InstallationFailed(e.to_string()))?;
        let launcher_activities = match self.adapter.list_launcher_activities().await {
            Ok(activities) => Some(activities),
            Err(error) => {
                warn!("could not resolve Android launcher activities: {error}");
                None
            }
        };
        let apps = match tokio::time::timeout(
            std::time::Duration::from_secs(12),
            self.adapter.list_apps(),
        )
        .await
        {
            Ok(Ok(apps)) => apps,
            Ok(Err(error)) => {
                warn!("could not refresh optional Waydroid app metadata: {error}");
                Vec::new()
            }
            Err(_) => {
                warn!(
                    "timed out refreshing optional Waydroid app metadata after 12s; continuing with Android PM records"
                );
                Vec::new()
            }
        };

        let synced = registry
            .sync_batch(|reg_apps| {
                let mut synced = Vec::with_capacity(installed_packages.len());
                let package_names = installed_packages
                    .iter()
                    .map(|package| package.package_name.as_str())
                    .collect::<std::collections::HashSet<_>>();

                for package in &installed_packages {
                    let app = apps
                        .iter()
                        .find(|app| app.package_name == package.package_name);
                    let launcher_activity = launcher_activities.as_ref().and_then(|activities| {
                        activities
                            .iter()
                            .find(|activity| activity.package_name == package.package_name)
                            .map(|activity| activity.activity_name.clone())
                    });

                    let existing_key = reg_apps
                        .iter()
                        .find(|(_, entry)| entry.metadata.package_name == package.package_name)
                        .map(|(id, _)| id.clone());

                    if let Some(existing_id) = existing_key {
                        let Some(mut existing) = reg_apps.remove(&existing_id) else {
                            continue;
                        };
                        let mut metadata = existing.metadata.clone();
                        if launcher_activities.is_some() {
                            metadata.activity_name = launcher_activity.clone().unwrap_or_default();
                        }
                        if let Some(app) = app {
                            if !app.label.trim().is_empty() {
                                metadata.label.clone_from(&app.label);
                            }
                            if !app.version_name.trim().is_empty()
                                && !app.version_name.eq_ignore_ascii_case("unknown")
                            {
                                metadata.version_name.clone_from(&app.version_name);
                            }
                            if app.icon_path.is_some() {
                                metadata.icon_path.clone_from(&app.icon_path);
                            }
                            if !app.permissions.is_empty() {
                                metadata.permissions.clone_from(&app.permissions);
                            }
                            if let Some(min_sdk) = app.min_sdk_version {
                                metadata.min_sdk_version = min_sdk;
                            }
                            if let Some(target_sdk) = app.target_sdk_version {
                                metadata.target_sdk_version = target_sdk;
                            }
                            if !app.native_abi.is_empty() {
                                let has_x86_64 = app.native_abi.iter().any(|abi| abi == "x86_64");
                                let has_x86 = app.native_abi.iter().any(|abi| abi == "x86");
                                let has_arm64 = app.native_abi.iter().any(|abi| abi == "arm64-v8a");
                                let has_arm32 = app
                                    .native_abi
                                    .iter()
                                    .any(|abi| abi == "armeabi-v7a" || abi == "armeabi");
                                metadata.supports_native_x86_64 = has_x86_64;
                                metadata.supports_native_x86 = has_x86;
                                metadata.supports_native_arm64 = has_arm64;
                                metadata.supports_native_arm32 = has_arm32;
                                metadata.requires_arm_translation =
                                    !has_x86_64 && (has_arm64 || (has_arm32 && !has_x86));
                            }
                        }
                        if let Some(version_code) = package.version_code {
                            metadata.version_code = version_code;
                        } else if metadata.version_code == 0
                            && let Some(app) = app
                            && app.version_code > 0
                        {
                            metadata.version_code = i64::from(app.version_code);
                        }

                        let new_id = AppId::new(
                            metadata.package_name.clone(),
                            metadata.activity_name.clone(),
                        );
                        let installed_at = existing.installed_at;
                        existing.app_id.clone_from(&new_id);
                        existing.config.app_id.clone_from(&new_id);
                        existing.runtime_info.app_id.clone_from(&new_id);
                        existing.update_metadata(metadata);
                        existing.mark_installed();
                        existing.installed_at = installed_at;
                        existing.set_runtime_available(true);
                        reg_apps.insert(new_id, existing);
                    } else {
                        let mut metadata = app.map_or_else(
                            || AppMetadata {
                                package_name: package.package_name.clone(),
                                activity_name: launcher_activity.clone().unwrap_or_default(),
                                ..AppMetadata::default()
                            },
                            |app| {
                                let has_x86_64 = app.native_abi.iter().any(|abi| abi == "x86_64");
                                let has_x86 = app.native_abi.iter().any(|abi| abi == "x86");
                                let has_arm64 = app.native_abi.iter().any(|abi| abi == "arm64-v8a");
                                let has_arm32 = app
                                    .native_abi
                                    .iter()
                                    .any(|abi| abi == "armeabi-v7a" || abi == "armeabi");
                                AppMetadata {
                                    package_name: app.package_name.clone(),
                                    activity_name: launcher_activity.clone().unwrap_or_default(),
                                    label: app.label.clone(),
                                    version_name: if app
                                        .version_name
                                        .eq_ignore_ascii_case("unknown")
                                    {
                                        String::new()
                                    } else {
                                        app.version_name.clone()
                                    },
                                    version_code: 0,
                                    icon_path: app.icon_path.clone(),
                                    categories: Vec::new(),
                                    permissions: app.permissions.clone(),
                                    min_sdk_version: app.min_sdk_version.unwrap_or_default(),
                                    target_sdk_version: app.target_sdk_version.unwrap_or_default(),
                                    supports_native_x86_64: has_x86_64,
                                    supports_native_x86: has_x86,
                                    supports_native_arm64: has_arm64,
                                    supports_native_arm32: has_arm32,
                                    requires_arm_translation: !has_x86_64
                                        && (has_arm64 || (has_arm32 && !has_x86)),
                                    icon_data: None,
                                    signer_sha256: None,
                                }
                            },
                        );
                        metadata.version_code = package.version_code.unwrap_or_else(|| {
                            app.map(|a| i64::from(a.version_code)).unwrap_or_default()
                        });
                        let app_id = AppId::new(
                            metadata.package_name.clone(),
                            metadata.activity_name.clone(),
                        );
                        let config = AppConfig {
                            app_id: app_id.clone(),
                            metadata: metadata.clone(),
                            ..AppConfig::default()
                        };
                        let mut registered =
                            mai_core::RegisteredApp::new(app_id.clone(), metadata, config);
                        registered.mark_installed();
                        registered.set_runtime_available(true);
                        reg_apps.insert(app_id, registered);
                    }
                    synced.push(package.package_name.clone());
                }

                let stale_ids: Vec<AppId> = reg_apps
                    .iter()
                    .filter(|(_, registered)| {
                        matches!(
                            registered.install_state,
                            mai_core::InstallState::Installed
                                | mai_core::InstallState::Installing
                                | mai_core::InstallState::Updating
                                | mai_core::InstallState::Uninstalling
                        ) && !package_names.contains(registered.metadata.package_name.as_str())
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                for stale_id in stale_ids {
                    reg_apps.remove(&stale_id);
                }

                Ok(synced)
            })
            .await
            .map_err(|error| PackageManagerError::DatabaseError(error.to_string()))?;

        Ok(synced)
    }
}

/// Waydroid backend that also provides APK validation without container
pub struct WaydroidValidationBackend {
    // Retained for constructor parity with `WaydroidPackageBackend::new`.
    #[allow(dead_code)]
    cache_dir: PathBuf,
}

impl WaydroidValidationBackend {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self { cache_dir }
    }
}

#[async_trait]
impl PackageBackend for WaydroidValidationBackend {
    async fn inspect(&self, apk_path: &Path) -> PackageManagerResult<ApkInspection> {
        mark_apk_inspector::apk::validate_standalone_apk_path(apk_path)
            .map_err(|error| PackageManagerError::InvalidPackage(error.to_string()))?;
        let bytes = read_apk_file(apk_path).await?;

        // Inspect using mark-apk-inspector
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
            signature,
            signer_sha256,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            size_bytes: bytes.len() as u64,
        })
    }

    async fn install(
        &self,
        _authorization: &TransactionAuthorization,
        _apk_path: &Path,
        _inspected_sha256: &str,
        _approved_permissions: &[String],
    ) -> PackageManagerResult<PackageInfo> {
        Err(PackageManagerError::InstallationFailed(
            "WaydroidValidationBackend does not support installation; use WaydroidPackageBackend"
                .to_string(),
        ))
    }

    async fn uninstall(
        &self,
        _authorization: &TransactionAuthorization,
        _package_id: &str,
    ) -> PackageManagerResult<()> {
        Err(PackageManagerError::RemovalFailed(
            "WaydroidValidationBackend does not support removal; use WaydroidPackageBackend"
                .to_string(),
        ))
    }

    async fn is_installed(&self, _package_id: &str) -> PackageManagerResult<bool> {
        Err(PackageManagerError::InstallationFailed(
            "WaydroidValidationBackend does not support package queries; use WaydroidPackageBackend".to_string(),
        ))
    }

    async fn installed_version_code(&self, _package_id: &str) -> PackageManagerResult<Option<i64>> {
        Err(PackageManagerError::InstallationFailed(
            "WaydroidValidationBackend does not support package queries; use WaydroidPackageBackend".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mai_waydroid_adapter::model::AppInfo;
    use mai_waydroid_adapter::{SessionState, WaydroidAdapter, WaydroidAdapterConfig};
    use std::path::PathBuf;

    async fn create_test_adapter() -> Arc<dyn WaydroidAdapterTrait> {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(mai_waydroid_adapter::MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                ..Default::default()
            }),
            ..Default::default()
        };
        Arc::new(WaydroidAdapter::new(config).await.unwrap())
    }

    #[cfg(unix)]
    fn filesystem_enforces_posix_modes(dir: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        let probe = dir.join(format!(".posix-mode-probe-{}", Uuid::new_v4()));
        if std::fs::create_dir(&probe).is_err() {
            return false;
        }
        let enforced = std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o700))
            .ok()
            .and_then(|()| std::fs::metadata(&probe).ok())
            .is_some_and(|meta| meta.permissions().mode() & 0o777 == 0o700);
        let _ = std::fs::remove_dir(&probe);
        enforced
    }

    #[tokio::test]
    async fn staged_apk_preserves_bytes_and_cleans_up_on_drop() {
        let cache = tempfile::tempdir().unwrap();
        let expected = b"same bytes that were inspected";
        let staged = stage_apk(cache.path(), expected).await.unwrap();
        let path = staged.path.clone();
        assert_eq!(tokio::fs::read(&path).await.unwrap(), expected);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if filesystem_enforces_posix_modes(cache.path()) {
                let dir_meta = std::fs::metadata(path.parent().unwrap()).unwrap();
                assert_eq!(dir_meta.permissions().mode() & 0o777, 0o700);
                let file_meta = std::fs::metadata(&path).unwrap();
                assert_eq!(file_meta.permissions().mode() & 0o777, 0o600);
            }
        }
        drop(staged);
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stage_apk_rejects_symlinked_cache_dir() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("real-cache");
        tokio::fs::create_dir_all(&target).await.unwrap();
        let symlink_cache = temp.path().join("link-cache");
        std::os::unix::fs::symlink(&target, &symlink_cache).unwrap();

        let err = match stage_apk(&symlink_cache, b"apk-bytes").await {
            Ok(_) => panic!("symlinked staging cache dir must fail closed"),
            Err(error) => error,
        };
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("symlinked directory"));
    }

    #[tokio::test]
    async fn waydroid_backend_inspects_apk() {
        let adapter = create_test_adapter().await;
        let temp_dir = tempfile::tempdir().unwrap();
        let backend = WaydroidPackageBackend::new(adapter.clone(), temp_dir.path().to_path_buf());

        // Test with invalid data - should return error
        let apk_path = temp_dir.path().join("test.apk");
        tokio::fs::write(&apk_path, b"not a valid apk")
            .await
            .unwrap();

        let result = backend.inspect(&apk_path).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn waydroid_validation_backend_works_without_adapter() {
        let backend = WaydroidValidationBackend::new(PathBuf::from("/tmp"));

        // Test with invalid data - should return error
        let temp_dir = tempfile::tempdir().unwrap();
        let apk_path = temp_dir.path().join("test.apk");
        tokio::fs::write(&apk_path, b"not a valid apk")
            .await
            .unwrap();

        let result = backend.inspect(&apk_path).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn waydroid_backend_syncs_registry_from_waydroid() {
        let adapter = create_test_adapter().await;
        adapter.initialize().await.unwrap();

        // Install some mock apps first
        adapter
            .install_apk(&PathBuf::from("/test/app1.apk"))
            .await
            .unwrap();
        adapter
            .install_apk(&PathBuf::from("/test/app2.apk"))
            .await
            .unwrap();

        let backend = WaydroidPackageBackend::new(adapter.clone(), PathBuf::from("/tmp"));

        // Create a temp registry directory
        let temp_dir = tempfile::tempdir().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        // Sync from Waydroid
        let synced = backend
            .sync_registry_from_waydroid(&registry)
            .await
            .unwrap();
        assert_eq!(synced.len(), 2);
        assert!(synced.iter().any(|p| p == "app1"));
        assert!(synced.iter().any(|p| p == "app2"));

        // Verify apps are in registry
        let app1 = registry.get_by_package("app1").await;
        assert!(app1.is_some());
        assert_eq!(app1.as_ref().unwrap().metadata.package_name, "app1");

        let app2 = registry.get_by_package("app2").await;
        assert!(app2.is_some());
        assert_eq!(app2.as_ref().unwrap().metadata.package_name, "app2");

        // Verify install state
        let app1_entry = app1.unwrap();
        assert!(matches!(
            app1_entry.install_state,
            mai_core::InstallState::Installed
        ));
    }

    #[tokio::test]
    async fn waydroid_backend_sync_registry_is_idempotent() {
        let adapter = create_test_adapter().await;
        adapter.initialize().await.unwrap();

        // Install one mock app
        adapter
            .install_apk(&PathBuf::from("/test/app1.apk"))
            .await
            .unwrap();

        let backend = WaydroidPackageBackend::new(adapter.clone(), PathBuf::from("/tmp"));

        let temp_dir = tempfile::tempdir().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        // First sync
        let synced1 = backend
            .sync_registry_from_waydroid(&registry)
            .await
            .unwrap();
        assert_eq!(synced1.len(), 1);

        // Second sync should not duplicate
        let synced2 = backend
            .sync_registry_from_waydroid(&registry)
            .await
            .unwrap();
        assert_eq!(synced2.len(), 1);

        // Verify only one entry exists
        let app = registry.get_by_package("app1").await;
        assert!(app.is_some());
        assert_eq!(registry.list().await.len(), 1);

        adapter.remove_app("app1").await.unwrap();
        assert!(
            backend
                .sync_registry_from_waydroid(&registry)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(registry.get_by_package("app1").await.is_none());
    }

    #[tokio::test]
    async fn waydroid_uninstall_rejects_token_for_different_package() {
        let adapter = create_test_adapter().await;
        adapter.initialize().await.unwrap();
        let backend = WaydroidPackageBackend::new(adapter, PathBuf::from("/tmp"));
        let token = TransactionAuthorization::new(
            TransactionOperation::Uninstall,
            "com.example.other",
            None,
            Uuid::new_v4(),
        );
        let error = backend
            .uninstall(&token, "com.example.target")
            .await
            .expect_err("uninstall token for another package must fail closed");
        assert!(matches!(error, PackageManagerError::PermissionDenied(_)));
    }

    #[tokio::test]
    async fn sync_registry_preserves_inspected_metadata_when_waydroid_list_is_sparse() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(mai_waydroid_adapter::MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                installed_apps: vec![AppInfo {
                    package_name: "org.example.reader".to_string(),
                    label: "Reader".to_string(),
                    version_name: String::new(),
                    version_code: 7,
                    installed: true,
                    icon_path: None,
                    permissions: Vec::new(),
                    native_abi: Vec::new(),
                    min_sdk_version: None,
                    target_sdk_version: None,
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let adapter: Arc<dyn WaydroidAdapterTrait> =
            Arc::new(WaydroidAdapter::new(config).await.unwrap());
        adapter.initialize().await.unwrap();
        let backend = WaydroidPackageBackend::new(adapter, PathBuf::from("/tmp"));

        let temp_dir = tempfile::tempdir().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();
        let signer = "f".repeat(64);
        let metadata = AppMetadata {
            package_name: "org.example.reader".to_string(),
            activity_name: String::new(),
            label: "Reader".to_string(),
            version_name: "2.4.1".to_string(),
            version_code: 7,
            icon_path: None,
            categories: Vec::new(),
            permissions: vec!["android.permission.INTERNET".to_string()],
            min_sdk_version: 26,
            target_sdk_version: 33,
            supports_native_x86_64: true,
            supports_native_x86: false,
            supports_native_arm64: false,
            supports_native_arm32: false,
            requires_arm_translation: false,
            icon_data: None,
            signer_sha256: Some(signer.clone()),
        };
        let app_config = AppConfig {
            app_id: AppId::new("org.example.reader".to_string(), String::new()),
            metadata: metadata.clone(),
            ..AppConfig::default()
        };
        registry
            .commit_fresh_install(metadata, app_config, None)
            .await
            .unwrap();

        backend
            .sync_registry_from_waydroid(&registry)
            .await
            .unwrap();
        let refreshed = registry.get_by_package("org.example.reader").await.unwrap();
        assert_eq!(refreshed.metadata.version_name, "2.4.1");
        assert_eq!(
            refreshed.metadata.permissions,
            vec!["android.permission.INTERNET".to_string()]
        );
        assert!(refreshed.metadata.supports_native_x86_64);
        assert_eq!(
            refreshed.metadata.signer_sha256.as_deref(),
            Some(signer.as_str())
        );
    }

    struct StubBridgeAdapter {
        props: std::collections::HashMap<String, String>,
        installed_package: parking_lot::Mutex<Option<mai_waydroid_adapter::InstalledPackage>>,
    }

    impl StubBridgeAdapter {
        fn new(props: std::collections::HashMap<String, String>) -> Self {
            Self {
                props,
                installed_package: parking_lot::Mutex::new(None),
            }
        }
    }

    #[async_trait]
    impl WaydroidAdapterTrait for StubBridgeAdapter {
        async fn initialize(&self) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn version_info(&self) -> Option<mai_waydroid_adapter::VersionInfo> {
            None
        }
        async fn install_apk(
            &self,
            _apk_path: &Path,
        ) -> mai_waydroid_adapter::WaydroidResult<mai_waydroid_adapter::InstallResult> {
            *self.installed_package.lock() = Some(mai_waydroid_adapter::InstalledPackage {
                package_name: "com.test.app".to_string(),
                version_code: None,
            });
            Ok(mai_waydroid_adapter::InstallResult {
                success: true,
                package_name: "com.test.app".to_string(),
                version_name: None,
                version_code: None,
                is_update: false,
                output: "Success".to_string(),
            })
        }
        async fn remove_app(
            &self,
            _package_name: &str,
        ) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
        async fn launch_app(
            &self,
            _app_id: &AppId,
        ) -> mai_waydroid_adapter::WaydroidResult<mai_waydroid_adapter::LaunchResult> {
            unreachable!()
        }
        async fn show_full_ui(&self) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
        async fn list_apps(&self) -> mai_waydroid_adapter::WaydroidResult<Vec<AppInfo>> {
            Ok(Vec::new())
        }
        async fn get_app_info(
            &self,
            _package_name: &str,
        ) -> mai_waydroid_adapter::WaydroidResult<Option<AppInfo>> {
            Ok(None)
        }
        async fn query_installed_package(
            &self,
            package_name: &str,
        ) -> mai_waydroid_adapter::WaydroidResult<Option<mai_waydroid_adapter::InstalledPackage>>
        {
            Ok(self
                .installed_package
                .lock()
                .clone()
                .filter(|p| p.package_name == package_name))
        }
        async fn list_installed_packages(
            &self,
        ) -> mai_waydroid_adapter::WaydroidResult<Vec<mai_waydroid_adapter::InstalledPackage>>
        {
            Ok(Vec::new())
        }
        async fn list_launcher_activities(
            &self,
        ) -> mai_waydroid_adapter::WaydroidResult<Vec<mai_waydroid_adapter::LauncherActivity>>
        {
            Ok(Vec::new())
        }
        async fn get_prop(
            &self,
            key: &str,
        ) -> mai_waydroid_adapter::WaydroidResult<Option<String>> {
            Ok(self.props.get(key).cloned())
        }
        async fn set_prop(
            &self,
            _key: &str,
            _value: &str,
        ) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
        async fn runtime_status(
            &self,
        ) -> mai_waydroid_adapter::WaydroidResult<mai_waydroid_adapter::RuntimeStatus> {
            unreachable!()
        }
        async fn start_session(&self) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
        async fn stop_session(&self) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
        async fn shutdown(&self, _stop_session: bool) -> mai_waydroid_adapter::WaydroidResult<()> {
            Ok(())
        }
    }

    #[test]
    fn architecture_mapping_distinguishes_armv7_arm64_x86_x86_64_and_universal() {
        let mk = |abis: &[&str], x86_64: bool, arm64: bool| ApkInspection {
            package_name: "com.example".to_string(),
            version_code: None,
            version_name: None,
            label: None,
            launcher_activity: None,
            min_sdk_version: None,
            target_sdk_version: None,
            requested_permissions: Vec::new(),
            supported_abis: abis.iter().map(|s| (*s).to_string()).collect(),
            has_native_x86_64: x86_64,
            has_native_arm64: arm64,
            needs_arm_translation: !x86_64
                && (arm64
                    || (abis
                        .iter()
                        .any(|abi| *abi == "armeabi-v7a" || *abi == "armeabi")
                        && !abis.contains(&"x86"))),
            signature: crate::SignatureVerification::Unsupported,
            signer_sha256: None,
            sha256: "0".repeat(64),
            size_bytes: 10,
        };

        assert_eq!(
            architecture_for_inspection(&mk(&["armeabi-v7a"], false, false)),
            super::super::Architecture::ArmV7
        );
        assert_eq!(
            architecture_for_inspection(&mk(&["armeabi"], false, false)),
            super::super::Architecture::ArmV7
        );
        assert_eq!(
            architecture_for_inspection(&mk(&["arm64-v8a"], false, true)),
            super::super::Architecture::Arm64
        );
        assert_eq!(
            architecture_for_inspection(&mk(&["x86_64"], true, false)),
            super::super::Architecture::X86_64
        );
        assert_eq!(
            architecture_for_inspection(&mk(&["x86"], false, false)),
            super::super::Architecture::X86
        );
        assert_eq!(
            architecture_for_inspection(&mk(&["arm64-v8a", "armeabi-v7a"], false, true)),
            super::super::Architecture::Universal
        );
        assert_eq!(
            architecture_for_inspection(&mk(&[], false, false)),
            super::super::Architecture::Universal
        );
    }

    #[tokio::test]
    async fn arm_preflight_rejects_broken_bridge_and_arm32_under_teto_and_labels_armv7_on_libndk() {
        let temp_dir = tempfile::tempdir().unwrap();
        let arm32_bytes =
            crate::apk_installer::tests::build_apk_bytes(&["lib/armeabi-v7a/libarm32.so"]);
        let arm32_path = temp_dir.path().join("arm32.apk");
        tokio::fs::write(&arm32_path, &arm32_bytes).await.unwrap();
        let arm32_sha = format!("{:x}", Sha256::digest(&arm32_bytes));

        let arm64_bytes =
            crate::apk_installer::tests::build_apk_bytes(&["lib/arm64-v8a/libarm64.so"]);
        let arm64_path = temp_dir.path().join("arm64.apk");
        tokio::fs::write(&arm64_path, &arm64_bytes).await.unwrap();
        let arm64_sha = format!("{:x}", Sha256::digest(&arm64_bytes));

        // 1) Broken bridge: abilist advertises arm64-v8a,armeabi-v7a, but native.bridge is unset
        let mut broken_props = std::collections::HashMap::new();
        broken_props.insert("ro.build.version.release".into(), "13".into());
        broken_props.insert("ro.build.version.sdk".into(), "33".into());
        broken_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a".into(),
        );
        let broken_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(broken_props)),
            temp_dir.path().join("cache-broken"),
        );
        let token = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_sha.clone()),
            Uuid::new_v4(),
        );
        let err = broken_backend
            .install(&token, &arm64_path, &arm64_sha, &[])
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            PackageManagerError::UnsupportedArchitecture(_)
        ));
        assert!(err.to_string().contains("Native Bridge is not configured"));

        // 2) Teto ARM64-only bridge: uses exec=0, exec64=0, ro.berberis.flags=android-mmap-noreserve,
        //    and MUST NOT advertise armeabi-v7a in ro.product.cpu.abilist.
        let mut teto_props = std::collections::HashMap::new();
        teto_props.insert("ro.build.version.release".into(), "13".into());
        teto_props.insert("ro.build.version.sdk".into(), "33".into());
        teto_props.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libberberis_arm64.so".into(),
        );
        teto_props.insert("ro.enable.native.bridge.exec".into(), "0".into());
        teto_props.insert("ro.enable.native.bridge.exec64".into(), "0".into());
        teto_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,arm64-v8a,x86".into(),
        );
        teto_props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());
        teto_props.insert("ro.berberis.flags".into(), "android-mmap-noreserve".into());
        let teto_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(teto_props.clone())),
            temp_dir.path().join("cache-teto"),
        );

        let token64 = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_sha.clone()),
            Uuid::new_v4(),
        );
        let info64 = teto_backend
            .install(&token64, &arm64_path, &arm64_sha, &[])
            .await
            .expect(
                "teto (exec=0, exec64=0, berberis flags, no armeabi-v7a) must accept arm64-v8a APK",
            );
        assert_eq!(info64.architecture, super::super::Architecture::Arm64);

        // arm64-v8a + x86 (without x86_64) MUST NOT bypass Native Bridge preflight:
        // Android's abilist prefers arm64-v8a over 32-bit x86.
        let arm64_x86_bytes = crate::apk_installer::tests::build_apk_bytes(&[
            "lib/arm64-v8a/libarm64.so",
            "lib/x86/libx86.so",
        ]);
        let arm64_x86_path = temp_dir.path().join("arm64_x86.apk");
        tokio::fs::write(&arm64_x86_path, &arm64_x86_bytes)
            .await
            .unwrap();
        let arm64_x86_sha = format!("{:x}", Sha256::digest(&arm64_x86_bytes));

        // Against a broken bridge advertising arm64-v8a, arm64-v8a + x86 must fail closed.
        let mut broken_arm64_x86_props = std::collections::HashMap::new();
        broken_arm64_x86_props.insert("ro.build.version.release".into(), "13".into());
        broken_arm64_x86_props.insert("ro.build.version.sdk".into(), "33".into());
        broken_arm64_x86_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,arm64-v8a,x86".into(),
        );
        let broken_arm64_x86_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(broken_arm64_x86_props)),
            temp_dir.path().join("cache-broken-arm64-x86"),
        );
        let token_arm64_x86_broken = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_x86_sha.clone()),
            Uuid::new_v4(),
        );
        let err_arm64_x86 = broken_arm64_x86_backend
            .install(
                &token_arm64_x86_broken,
                &arm64_x86_path,
                &arm64_x86_sha,
                &[],
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err_arm64_x86,
            PackageManagerError::UnsupportedArchitecture(_)
        ));
        assert!(
            err_arm64_x86
                .to_string()
                .contains("Native Bridge is not configured")
        );

        // Against healthy Teto, arm64-v8a + x86 succeeds.
        let token_arm64_x86_ok = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_x86_sha.clone()),
            Uuid::new_v4(),
        );
        teto_backend
            .install(&token_arm64_x86_ok, &arm64_x86_path, &arm64_x86_sha, &[])
            .await
            .expect("healthy teto must accept arm64-v8a + x86 APK");

        // Against vanilla x86_64,x86 (no arm64-v8a in abilist), arm64-v8a + x86 runs natively on x86.
        let mut vanilla_x86_props = std::collections::HashMap::new();
        vanilla_x86_props.insert("ro.build.version.release".into(), "13".into());
        vanilla_x86_props.insert("ro.build.version.sdk".into(), "33".into());
        vanilla_x86_props.insert("ro.product.cpu.abilist".into(), "x86_64,x86".into());
        let vanilla_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(vanilla_x86_props)),
            temp_dir.path().join("cache-vanilla-x86"),
        );
        let token_arm64_x86_vanilla = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_x86_sha.clone()),
            Uuid::new_v4(),
        );
        vanilla_backend
            .install(
                &token_arm64_x86_vanilla,
                &arm64_x86_path,
                &arm64_x86_sha,
                &[],
            )
            .await
            .expect("vanilla x86_64,x86 container without arm64-v8a should install native x86");

        // Misconfigured teto claiming armeabi-v7a rejects BOTH arm32 and arm64 APKs cleanly.
        let mut teto_with_arm32_props = teto_props.clone();
        teto_with_arm32_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a".into(),
        );
        let teto_with_arm32_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(teto_with_arm32_props)),
            temp_dir.path().join("cache-teto-arm32-misconfig"),
        );
        let token32 = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm32_sha.clone()),
            Uuid::new_v4(),
        );
        let err32 = teto_with_arm32_backend
            .install(&token32, &arm32_path, &arm32_sha, &[])
            .await
            .unwrap_err();
        assert!(matches!(
            err32,
            PackageManagerError::UnsupportedArchitecture(_)
        ));
        assert!(err32.to_string().contains("ARM64-only"));

        let token64_misconfig = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_sha.clone()),
            Uuid::new_v4(),
        );
        let err64_misconfig = teto_with_arm32_backend
            .install(&token64_misconfig, &arm64_path, &arm64_sha, &[])
            .await
            .unwrap_err();
        assert!(matches!(
            err64_misconfig,
            PackageManagerError::UnsupportedArchitecture(_)
        ));
        assert!(err64_misconfig.to_string().contains("ARM64-only"));

        // Misconfigured teto missing ro.berberis.flags fails preflight cleanly.
        let mut missing_flags_teto_props = teto_props.clone();
        missing_flags_teto_props.remove("ro.berberis.flags");
        let missing_flags_teto_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(missing_flags_teto_props)),
            temp_dir.path().join("cache-missing-flags-teto"),
        );
        let token_missing_flags = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_sha.clone()),
            Uuid::new_v4(),
        );
        let err_missing_flags = missing_flags_teto_backend
            .install(&token_missing_flags, &arm64_path, &arm64_sha, &[])
            .await
            .unwrap_err();
        assert!(matches!(
            err_missing_flags,
            PackageManagerError::UnsupportedArchitecture(_)
        ));
        assert!(
            err_missing_flags
                .to_string()
                .contains("android-mmap-noreserve")
        );

        // Misconfigured teto with non-zero exec64=1 must fail preflight cleanly.
        let mut bad_teto_props = teto_props;
        bad_teto_props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        let bad_teto_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(bad_teto_props)),
            temp_dir.path().join("cache-bad-teto"),
        );
        let token_bad_teto = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm64_sha.clone()),
            Uuid::new_v4(),
        );
        let err_bad_teto = bad_teto_backend
            .install(&token_bad_teto, &arm64_path, &arm64_sha, &[])
            .await
            .unwrap_err();
        assert!(matches!(
            err_bad_teto,
            PackageManagerError::UnsupportedArchitecture(_)
        ));
        assert!(err_bad_teto.to_string().contains("exec64=0"));

        // 3) Active libndk with ARM32+ARM64: armeabi-v7a-only APK is labeled ArmV7 (not Arm64)
        let mut libndk_props = std::collections::HashMap::new();
        libndk_props.insert("ro.build.version.release".into(), "13".into());
        libndk_props.insert("ro.build.version.sdk".into(), "33".into());
        libndk_props.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        libndk_props.insert("ro.enable.native.bridge.exec".into(), "1".into());
        libndk_props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        libndk_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi".into(),
        );
        libndk_props.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
        libndk_props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());
        let libndk_backend = WaydroidPackageBackend::new(
            Arc::new(StubBridgeAdapter::new(libndk_props)),
            temp_dir.path().join("cache-libndk"),
        );

        let token_v7a = TransactionAuthorization::new(
            TransactionOperation::Install,
            "com.test.app",
            Some(arm32_sha.clone()),
            Uuid::new_v4(),
        );
        let info_v7a = libndk_backend
            .install(&token_v7a, &arm32_path, &arm32_sha, &[])
            .await
            .expect("libndk must accept armeabi-v7a APK");
        assert_eq!(info_v7a.architecture, super::super::Architecture::ArmV7);
    }

    #[tokio::test]
    async fn sync_registry_populates_32bit_and_64bit_abi_metadata_accurately() {
        let mk_app = |pkg: &str, abis: &[&str]| AppInfo {
            package_name: pkg.to_string(),
            label: pkg.to_string(),
            version_name: "1.0".to_string(),
            version_code: 1,
            installed: true,
            icon_path: None,
            permissions: Vec::new(),
            native_abi: abis.iter().map(|s| (*s).to_string()).collect(),
            min_sdk_version: Some(24),
            target_sdk_version: Some(34),
        };

        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(mai_waydroid_adapter::MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                installed_apps: vec![
                    mk_app("org.example.arm32v7", &["armeabi-v7a"]),
                    mk_app("org.example.arm32legacy", &["armeabi"]),
                    mk_app("org.example.arm64", &["arm64-v8a"]),
                    mk_app("org.example.dualarm", &["arm64-v8a", "armeabi-v7a"]),
                    mk_app("org.example.x86", &["x86"]),
                    mk_app("org.example.x86_64", &["x86_64"]),
                    mk_app("org.example.arm_and_x86", &["armeabi-v7a", "x86"]),
                    mk_app("org.example.arm64_and_x86", &["arm64-v8a", "x86"]),
                    mk_app("org.example.purejava", &[]),
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        let adapter: Arc<dyn WaydroidAdapterTrait> =
            Arc::new(WaydroidAdapter::new(config).await.unwrap());
        adapter.initialize().await.unwrap();
        let backend = WaydroidPackageBackend::new(adapter, PathBuf::from("/tmp"));

        let temp_dir = tempfile::tempdir().unwrap();
        let registry = AppRegistry::new(temp_dir.path()).await.unwrap();

        // Pre-seed one entry with stale ABI flags to exercise the existing-entry update branch.
        let stale_meta = AppMetadata {
            package_name: "org.example.arm32v7".to_string(),
            supports_native_x86_64: true,
            supports_native_x86: false,
            supports_native_arm64: false,
            supports_native_arm32: false,
            requires_arm_translation: false,
            ..AppMetadata::default()
        };
        let stale_cfg = AppConfig {
            app_id: AppId::new("org.example.arm32v7".to_string(), String::new()),
            metadata: stale_meta.clone(),
            ..AppConfig::default()
        };
        registry
            .commit_fresh_install(stale_meta, stale_cfg, None)
            .await
            .unwrap();

        backend
            .sync_registry_from_waydroid(&registry)
            .await
            .unwrap();

        let cases = [
            ("org.example.arm32v7", false, false, false, true, true),
            ("org.example.arm32legacy", false, false, false, true, true),
            ("org.example.arm64", false, false, true, false, true),
            ("org.example.dualarm", false, false, true, true, true),
            ("org.example.x86", false, true, false, false, false),
            ("org.example.x86_64", true, false, false, false, false),
            ("org.example.arm_and_x86", false, true, false, true, false),
            ("org.example.arm64_and_x86", false, true, true, false, true),
            ("org.example.purejava", false, false, false, false, false),
        ];

        for (pkg, x64, x86, a64, a32, needs_arm) in cases {
            let entry = registry
                .get_by_package(pkg)
                .await
                .unwrap_or_else(|| panic!("missing synced package {pkg}"));
            let m = &entry.metadata;
            assert_eq!(
                m.supports_native_x86_64, x64,
                "{pkg} supports_native_x86_64"
            );
            assert_eq!(m.supports_native_x86, x86, "{pkg} supports_native_x86");
            assert_eq!(m.supports_native_arm64, a64, "{pkg} supports_native_arm64");
            assert_eq!(m.supports_native_arm32, a32, "{pkg} supports_native_arm32");
            assert_eq!(
                m.requires_arm_translation, needs_arm,
                "{pkg} requires_arm_translation"
            );
        }
    }
}
