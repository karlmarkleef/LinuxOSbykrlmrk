//! Shared types for MAI Package Manager
//!
//! This module contains all shared type definitions used across the package manager
//! and its backends (APK, Flatpak, AUR).

use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Package installation status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallStatus {
    Pending,
    Downloading,
    Verifying,
    Installing,
    Installed,
    Failed,
    Removed,
}

/// Package information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub version_code: Option<i32>,
    pub description: String,
    pub summary: String,
    pub icon_url: Option<String>,
    pub developer: String,
    pub developer_url: Option<String>,
    pub license: String,
    pub size_bytes: u64,
    pub installed_size: u64,
    pub installed_date: Option<SystemTime>,
    pub update_available: bool,
    pub latest_version: Option<String>,
    pub architecture: Architecture,
    pub min_sdk_version: Option<i32>,
    pub target_sdk_version: Option<i32>,
    pub permissions: Option<Vec<String>>,
    #[serde(default)]
    pub android_metadata: Option<AndroidPackageMetadata>,
    pub features: Vec<String>,
    pub screenshots: Vec<String>,
    pub rating: Option<f32>,
    pub review_count: u32,
    pub installed: bool,
    pub source: PackageSource,
    pub update_date: Option<SystemTime>,
    pub signature: Option<String>,
    pub signatures: Vec<String>,
    pub installed_path: Option<PathBuf>,
    pub apk_path: Option<PathBuf>,
}

impl Default for PackageInfo {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            version: String::new(),
            version_code: None,
            description: String::new(),
            summary: String::new(),
            icon_url: None,
            developer: String::new(),
            developer_url: None,
            license: String::new(),
            size_bytes: 0,
            installed_size: 0,
            installed_date: None,
            update_available: false,
            latest_version: None,
            architecture: Architecture::X86_64,
            min_sdk_version: None,
            target_sdk_version: None,
            permissions: None,
            android_metadata: None,
            features: Vec::new(),
            screenshots: Vec::new(),
            rating: None,
            review_count: 0,
            installed: false,
            source: PackageSource::Unknown,
            update_date: None,
            signature: None,
            signatures: Vec::new(),
            installed_path: None,
            apk_path: None,
        }
    }
}

/// Android-specific metadata parsed from an APK manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AndroidPackageMetadata {
    pub application_label: Option<String>,
    pub version_name: Option<String>,
    pub version_code: Option<u64>,
    pub min_sdk_version: Option<u32>,
    pub target_sdk_version: Option<u32>,
    /// `Some(vec![])` means the manifest was parsed and requested no permissions.
    pub requested_permissions: Vec<String>,
}

/// Proof that a real APK signature verifier accepted a package.
///
/// The verifier name is private and there is no public constructor, so a
/// downstream crate cannot fabricate a verified result. Today this type can
/// only be built by this crate's tests because no real verifier exists; a real
/// verifier will be the only production constructor.
///
/// ```compile_fail
/// use mai_package_manager::VerifiedSignature;
///
/// // The tuple/struct field is private.
/// let _ = VerifiedSignature {
///     verifier: "forged".to_string(),
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct VerifiedSignature {
    verifier: String,
}

impl VerifiedSignature {
    /// Record a verifier's acceptance.
    ///
    /// Test-only until a real verifier backend exists: a production build has
    /// no way to construct this type, which is the intended fail-closed state.
    #[cfg(test)]
    pub(crate) fn for_tests(verifier: impl Into<String>) -> Self {
        Self {
            verifier: verifier.into(),
        }
    }

    /// Production constructor used only after a real APK signature verifier
    /// reported `ApkSignatureStatus::Verified`.
    pub(crate) fn from_apk(details: &mark_apk_inspector::signature::VerifiedApkSignature) -> Self {
        let mut verifier = String::from("apk-v2/v3-webpki");
        verifier.push_str(&format!(";scheme={}", details.scheme.as_str()));
        verifier.push_str(&format!(";signer={}", details.signer_certificate_sha256));
        let algorithms = details
            .algorithms
            .iter()
            .map(|algorithm| algorithm.as_str())
            .collect::<Vec<_>>()
            .join(",");
        verifier.push_str(&format!(";algorithms={algorithms}"));
        Self { verifier }
    }

    /// Name of the verifier that accepted the signature.
    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    /// Extract the verified signer certificate SHA-256 fingerprint recorded by
    /// the verifier, when present and non-empty.
    pub fn signer_sha256(&self) -> Option<&str> {
        self.verifier
            .split(';')
            .find_map(|part| part.strip_prefix("signer="))
            .filter(|value| !value.is_empty())
    }
}

/// Result of APK signature verification.
///
/// An installation must never claim a package was signature-verified unless a
/// real verifier produced [`SignatureVerification::Verified`]. Backends without
/// a verifier must report [`SignatureVerification::Unsupported`], and the
/// transaction layer fails closed unless unverified packages are explicitly
/// allowed by policy.
///
/// Serialization round-trips `Unsupported` and `Invalid`, but deliberately
/// refuses to deserialize `Verified` (and therefore any forged
/// `{"Verified": ...}` payload). Verified state is not transferable data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub enum SignatureVerification {
    /// No signature verifier is available; the APK was not checked.
    #[default]
    Unsupported,
    /// A verifier checked the APK and rejected it.
    Invalid(String),
    /// A verifier checked the APK and accepted it.
    Verified { verifier: VerifiedSignature },
}

impl SignatureVerification {
    /// Return the verified signer certificate SHA-256 fingerprint when the
    /// signature was verified.
    pub fn signer_sha256(&self) -> Option<&str> {
        match self {
            SignatureVerification::Verified { verifier } => verifier.signer_sha256(),
            SignatureVerification::Unsupported | SignatureVerification::Invalid(_) => None,
        }
    }
}

impl<'de> Deserialize<'de> for SignatureVerification {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct SignatureVisitor;

        impl<'de> serde::de::Visitor<'de> for SignatureVisitor {
            type Value = SignatureVerification;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(
                    "an APK signature verification result (Unsupported or Invalid); \
                     Verified state is never deserialized",
                )
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                match value {
                    "Unsupported" => Ok(SignatureVerification::Unsupported),
                    "Verified" => Err(E::custom(
                        "refusing to deserialize a Verified APK signature; verified state is not transferable",
                    )),
                    other => Err(E::unknown_variant(
                        other,
                        &["Unsupported", "Invalid", "Verified"],
                    )),
                }
            }

            fn visit_enum<A>(self, data: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::EnumAccess<'de>,
            {
                use serde::de::VariantAccess;

                let (variant, variant_data): (String, _) = data.variant()?;
                match variant.as_str() {
                    "Unsupported" => {
                        variant_data.unit_variant()?;
                        Ok(SignatureVerification::Unsupported)
                    }
                    "Invalid" => {
                        let reason: String = variant_data.newtype_variant()?;
                        Ok(SignatureVerification::Invalid(reason))
                    }
                    "Verified" => Err(serde::de::Error::custom(
                        "refusing to deserialize a Verified APK signature; verified state is not transferable",
                    )),
                    other => Err(serde::de::Error::unknown_variant(
                        other,
                        &["Unsupported", "Invalid", "Verified"],
                    )),
                }
            }
        }

        deserializer.deserialize_enum(
            "SignatureVerification",
            &["Unsupported", "Invalid", "Verified"],
            SignatureVisitor,
        )
    }
}

#[cfg(test)]
mod signature_tests {
    use super::*;

    #[test]
    fn verified_signature_serializes_but_never_deserializes() {
        let verified = SignatureVerification::Verified {
            verifier: VerifiedSignature::for_tests("test-verifier-v1"),
        };

        let json = serde_json::to_string(&verified).expect("serialize verified result");
        assert!(json.contains("test-verifier-v1"));

        let error = serde_json::from_str::<SignatureVerification>(&json)
            .expect_err("verified state must not be deserializable");
        assert!(
            error.to_string().contains("Verified"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn forged_verified_payload_is_rejected() {
        let forged = r#"{"Verified":{"verifier":"forged"}}"#;
        let error = serde_json::from_str::<SignatureVerification>(forged)
            .expect_err("forged verified payload must be rejected");
        assert!(
            error.to_string().contains("Verified"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn unverified_states_round_trip() {
        let unsupported: SignatureVerification =
            serde_json::from_str("\"Unsupported\"").expect("unsupported round-trip");
        assert_eq!(unsupported, SignatureVerification::Unsupported);

        let invalid: SignatureVerification =
            serde_json::from_str(r#"{"Invalid":"bad digest"}"#).expect("invalid round-trip");
        assert_eq!(
            invalid,
            SignatureVerification::Invalid("bad digest".to_string())
        );
    }

    #[test]
    fn verified_signature_formats_without_empty_segments_and_extracts_signer() {
        let expected = "a".repeat(64);
        let details = mark_apk_inspector::signature::VerifiedApkSignature {
            scheme: mark_apk_inspector::signature::ApkSignatureScheme::V2,
            signer_certificate_sha256: expected.clone(),
            algorithms: vec![mark_apk_inspector::signature::ApkSignatureAlgorithm::RsaPkcs1Sha256],
        };
        let verified = VerifiedSignature::from_apk(&details);
        assert!(!verified.verifier().contains(";;"));
        assert_eq!(verified.signer_sha256(), Some(expected.as_str()));
        let status = SignatureVerification::Verified { verifier: verified };
        assert_eq!(status.signer_sha256(), Some(expected.as_str()));
    }
}

/// Package architecture
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Architecture {
    #[default]
    X86_64,
    Arm64,
    ArmV7,
    X86,
    Universal,
}

/// Package source
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PackageSource {
    OfficialRepository,
    ThirdPartyRepository,
    Flatpak,
    AUR,
    Local,
    #[default]
    Unknown,
}

/// Package installation progress
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallProgress {
    pub package_id: String,
    pub status: InstallStatus,
    pub progress_percent: f32,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub current_file: String,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub error: Option<String>,
}

/// Package manager configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManagerConfig {
    pub repositories: Vec<Repository>,
    pub cache_dir: PathBuf,
    pub install_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub max_concurrent_downloads: usize,
    pub max_concurrent_installs: usize,
    pub verify_signatures: bool,
    pub allow_untrusted: bool,
    pub auto_update: bool,
    pub update_interval_hours: u64,
    pub cache_ttl_hours: u64,
    pub max_cache_size_mb: u64,
    pub parallel_downloads: usize,
    pub allow_downgrade: bool,
    pub auto_remove_orphans: bool,
}

impl Default for PackageManagerConfig {
    fn default() -> Self {
        Self {
            repositories: Vec::new(),
            cache_dir: PathBuf::from("/var/cache/mai-packages"),
            install_dir: PathBuf::from("/var/lib/mai-packages"),
            temp_dir: PathBuf::from("/tmp/mai-packages"),
            max_concurrent_downloads: 4,
            max_concurrent_installs: 2,
            verify_signatures: true,
            allow_untrusted: false,
            auto_update: false,
            update_interval_hours: 24,
            cache_ttl_hours: 168, // 1 week
            max_cache_size_mb: 2048,
            parallel_downloads: 4,
            allow_downgrade: false,
            auto_remove_orphans: true,
        }
    }
}

/// Package repository
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repository {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub priority: i32,
    pub gpg_key: Option<String>,
    pub architecture: Vec<Architecture>,
    pub components: Vec<String>,
}

impl Default for Repository {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            enabled: true,
            priority: 0,
            gpg_key: None,
            architecture: vec![Architecture::X86_64, Architecture::Arm64],
            components: vec!["main".to_string()],
        }
    }
}

/// Package installation request
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstallRequest {
    pub package_ids: Vec<String>,
    pub source: Option<PackageSource>,
    pub version: Option<String>,
    pub force_reinstall: bool,
    pub ignore_dependencies: bool,
    pub dry_run: bool,
    pub no_recommends: bool,
    pub allow_downgrade: bool,
    pub target_dir: Option<PathBuf>,
}

/// Package removal request
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RemoveRequest {
    pub package_ids: Vec<String>,
    pub remove_dependencies: bool,
    pub purge_config: bool,
    pub dry_run: bool,
}

/// Package search query
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub query: String,
    pub category: Option<String>,
    pub architecture: Option<Architecture>,
    pub source: Option<PackageSource>,
    pub installed_only: bool,
    pub updates_only: bool,
    pub limit: usize,
    pub offset: usize,
    pub sort_by: SearchSort,
    pub sort_order: SortOrder,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            category: None,
            architecture: None,
            source: None,
            installed_only: false,
            updates_only: false,
            limit: 50,
            offset: 0,
            sort_by: SearchSort::Relevance,
            sort_order: SortOrder::Descending,
        }
    }
}

/// Search sort options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SearchSort {
    #[default]
    Relevance,
    Name,
    Version,
    Rating,
    Downloads,
    Size,
    Date,
}

/// Sort order
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortOrder {
    Ascending,
    #[default]
    Descending,
}

/// Package search result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub packages: Vec<PackageInfo>,
    pub total_results: usize,
    pub page: usize,
    pub per_page: usize,
    pub total_pages: usize,
}

/// Package manager state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManagerState {
    pub locked: bool,
    pub lock_owner: Option<String>,
    pub last_update: Option<SystemTime>,
    pub pending_operations: Vec<PendingOperation>,
    pub cache_size_bytes: u64,
    pub database_version: u32,
}

/// Pending operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingOperation {
    pub id: Uuid,
    pub operation_type: OperationType,
    pub package_id: String,
    pub status: OperationStatus,
    pub progress: f32,
    pub started_at: SystemTime,
    pub updated_at: SystemTime,
    pub error: Option<String>,
}

/// Operation type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OperationType {
    #[default]
    Install,
    Remove,
    Update,
    Purge,
    Upgrade,
    Downgrade,
    Configure,
    Verify,
    Clean,
    Autoremove,
}

/// Operation status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OperationStatus {
    #[default]
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// Result of APK validation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApkValidationResult {
    pub valid: bool,
    pub package_name: String,
    #[serde(default)]
    pub android_metadata: Option<AndroidPackageMetadata>,
    pub supported_abis: Vec<String>,
    pub has_native_x86_64: bool,
    pub has_native_arm64: bool,
    pub needs_arm_translation: bool,
    pub translation_method: String,
    pub file_count: usize,
    pub file_size: u64,
    pub already_installed: bool,
    pub validation_errors: Vec<String>,
}

impl Default for ApkValidationResult {
    fn default() -> Self {
        Self {
            valid: false,
            package_name: String::new(),
            android_metadata: None,
            supported_abis: Vec::new(),
            has_native_x86_64: false,
            has_native_arm64: false,
            needs_arm_translation: false,
            translation_method: "none".to_string(),
            file_count: 0,
            file_size: 0,
            already_installed: false,
            validation_errors: Vec::new(),
        }
    }
}
