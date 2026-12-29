//! ARM32 / ARM64 Native Bridge detection, ABI compatibility & policy checks.
//!
//! Integrates directly with [`WaydroidCli`] so MAI can distinguish native
//! `x86_64`/`x86` execution from `arm64-v8a`, `armeabi-v7a`, and `armeabi`
//! translation **independently** (never assuming ARM32 works merely because
//! ARM64 is reported or vice versa).
//!
//! Note: Proprietary translation binaries (e.g. `libndk_translation` from
//! Google prebuilts referenced by `caffeinepx/waydroid_script` commit
//! `9fa3999bca87ea38cb11afcae2e0c77e3f365383`, and Intel `libhoudini`) are
//! **never** bundled or redistributed inside Mark Linux. Runtime installation
//! must go through verified opt-in helpers such as `mark-arm-bridge` (or FOSS
//! `teto` / `libberberis_arm64` for Android 13 ARM64-only).

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::WaydroidAdapterTrait;
use crate::cli::WaydroidCli;
use crate::error::WaydroidResult;

/// Pinned upstream `caffeinepx/waydroid_script` commit audited by Mark Linux.
pub const WAYDROID_SCRIPT_PINNED_COMMIT: &str = "9fa3999bca87ea38cb11afcae2e0c77e3f365383";

/// Pinned upstream commit for Android 11 `libndk_translation` payload.
pub const LIBNDK_ANDROID11_COMMIT: &str = "9324a8914b649b885dad6f2bfd14a67e5d1520bf";

/// Pinned upstream commit for Android 13 `libndk_translation` 0.2.3 payload.
pub const LIBNDK_ANDROID13_COMMIT: &str = "68734c52556d3d7a6db34c603dd9276915c29f2f";

/// Pinned upstream MD5 for Android 13 `libndk_translation` 0.2.3 payload.
pub const LIBNDK_ANDROID13_EXPECTED_MD5: &str = "0b2207c490fcb400aa5c87fcf0d52d38";

/// Pinned upstream SHA-256 for Android 13 `libndk_translation` 0.2.3 payload.
pub const LIBNDK_ANDROID13_EXPECTED_SHA256: &str =
    "a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0";

/// Pinned upstream MD5 for Android 11 `libndk_translation` payload.
pub const LIBNDK_ANDROID11_EXPECTED_MD5: &str = "c9572672d1045594448068079b34c350";

/// Pinned `libndk_translation` shared library name.
pub const LIBNDK_LIBRARY_NAME: &str = "libndk_translation.so";

/// License identifier for Google/ChromeOS `libndk_translation` prebuilts.
pub const LIBNDK_LICENSE: &str = "ARM_TO_AMD_DBT_LICENSE";

/// Pinned `libhoudini` shared library name.
pub const LIBHOUDINI_LIBRARY_NAME: &str = "libhoudini.so";

/// Pinned upstream commit for Android 11 `libhoudini` (WSA 11).
pub const LIBHOUDINI_ANDROID11_REF: &str = "81f2a51ef539a35aead396ab7fce2adf89f46e88";

/// Pinned upstream MD5 for Android 11 `libhoudini` (WSA 11).
pub const LIBHOUDINI_ANDROID11_EXPECTED_MD5: &str = "fbff756612b4144797fbc99eadcb6653";

/// Pinned upstream commit for Android 13 `libhoudini` (ChromeOS R130).
pub const LIBHOUDINI_ANDROID13_CROS_R130_REF: &str = "740353bf4391969902bc80ee2a9258db18481b45";

/// Pinned upstream MD5 for Android 13 `libhoudini` (ChromeOS R130).
pub const LIBHOUDINI_ANDROID13_CROS_R130_EXPECTED_MD5: &str = "d4824c0c00e8fa9611e1db5124ec61f9";

/// Pinned upstream SHA-256 for Android 13 `libhoudini` (ChromeOS R130).
pub const LIBHOUDINI_ANDROID13_CROS_R130_EXPECTED_SHA256: &str =
    "a1503c46f4836ebaa7ae9b24752fcd0820d2d395ea181b14f75c9919cbae1413";

/// Pinned upstream commit for Android 14 `libhoudini` (HPE `kiwi_x86_64`, `hpe_ukw1_250103`).
pub const LIBHOUDINI_ANDROID14_HPE_UKW1_REF: &str = "7e21ea3f63bd89e9e8af54e32da41bd8b65c93a1";

/// Pinned upstream MD5 for Android 14 `libhoudini` (`hpe_ukw1_250103`).
pub const LIBHOUDINI_ANDROID14_HPE_UKW1_EXPECTED_MD5: &str = "f8cf5db10e5fdb9b77e98e515a9b08c9";

/// Pinned upstream SHA-256 for Android 14 `libhoudini` (`hpe_ukw1_250103`).
pub const LIBHOUDINI_ANDROID14_HPE_UKW1_EXPECTED_SHA256: &str =
    "2459a1d39ffde2d19ce3d45196f2d92c222f7ba09db2048f26449eb310c3bd84";

/// Pinned upstream commit for `libhoudini` (HPE Android 13/14).
pub const LIBHOUDINI_ANDROID14_HPE_REF: &str = "2f8f088671182e17e67321e098e8411a3972a628";

/// Pinned upstream MD5 for `libhoudini` (HPE Android 13/14).
pub const LIBHOUDINI_ANDROID14_HPE_EXPECTED_MD5: &str = "37fe0899f1e4da7f9a724cca1c1ab1ea";

/// Pinned upstream SHA-256 for `libhoudini` (HPE Android 13/14).
pub const LIBHOUDINI_ANDROID14_HPE_EXPECTED_SHA256: &str =
    "2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5";

/// License identifier for Intel `libhoudini` prebuilts.
pub const LIBHOUDINI_LICENSE: &str = "Intel Houdini proprietary";

/// Default Waydroid data directory on Linux hosts.
pub const DEFAULT_WAYDROID_DATA_DIR: &str = "/var/lib/waydroid";

/// Pinned `teto` (`libberberis`) ARM64-only shared library name.
pub const TETO_LIBRARY_NAME: &str = "libberberis_arm64.so";

/// Pinned `teto` release tag for Android 13 (`teto-waydroid-a13`).
pub const TETO_ANDROID13_RELEASE_TAG: &str = "teto-waydroid-a13";

/// Pinned `teto` payload variant name for Android 13 (`teto-a13-v1.0.0`).
pub const TETO_ANDROID13_VARIANT: &str = "teto-a13-v1.0.0";

/// Pinned `teto` release version for Android 13.
pub const TETO_ANDROID13_VERSION: &str = "1.0.0";

/// Pinned SHA-256 for Android 13 `teto` v1.0.0 payload (`teto-a13-files.zip`).
pub const TETO_ANDROID13_EXPECTED_SHA256: &str =
    "8a70cd0129ab9a6fedc3c53088ae031e9e3db0797df41e99990463080b085030";

/// Mandatory Berberis flag token required in `ro.berberis.flags` for `teto`.
pub const TETO_REQUIRED_BERBERIS_FLAG: &str = "android-mmap-noreserve";

/// License identifier for FOSS `teto` (`libberberis`).
pub const TETO_LICENSE: &str = "Apache-2.0";

/// Recognized ARM translation engines on Waydroid x86_64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NativeBridgeKind {
    #[default]
    None,
    LibNdk,
    LibHoudini,
    Teto,
    Other,
}

impl NativeBridgeKind {
    pub fn from_property(value: &str) -> Self {
        let lower = value.trim().to_ascii_lowercase();
        if lower.is_empty() || lower == "0" || lower == "none" {
            Self::None
        } else if lower.contains("libndk") || lower.contains("ndk_translation") {
            Self::LibNdk
        } else if lower.contains("houdini") {
            Self::LibHoudini
        } else if lower.contains("berberis") || lower.contains("teto") {
            Self::Teto
        } else {
            Self::Other
        }
    }

    /// Canonical bridge library filename for recognized backends.
    pub const fn library_name(self) -> Option<&'static str> {
        match self {
            Self::LibNdk => Some(LIBNDK_LIBRARY_NAME),
            Self::LibHoudini => Some(LIBHOUDINI_LIBRARY_NAME),
            Self::Teto => Some(TETO_LIBRARY_NAME),
            Self::None | Self::Other => None,
        }
    }

    /// Whether this bridge backend supports 32-bit ARM (`armeabi-v7a` / `armeabi`).
    ///
    /// Note: `Teto` (`libberberis_arm64.so`) is ARM64-only and does NOT support ARM32.
    pub const fn supports_arm32(self) -> bool {
        match self {
            Self::LibNdk | Self::LibHoudini | Self::Other => true,
            Self::Teto | Self::None => false,
        }
    }

    /// Whether this bridge backend supports 64-bit ARM (`arm64-v8a`).
    pub const fn supports_arm64(self) -> bool {
        match self {
            Self::LibNdk | Self::LibHoudini | Self::Teto | Self::Other => true,
            Self::None => false,
        }
    }
}

/// Static capability and licensing metadata for an audited Native Bridge backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct NativeBridgeBackendMetadata {
    pub kind: NativeBridgeKind,
    pub library_name: &'static str,
    pub supported_android_versions: &'static [&'static str],
    pub supports_arm32: bool,
    pub supports_arm64: bool,
    pub license: &'static str,
    pub is_foss: bool,
}

/// Audited upstream pinned payload reference for a Native Bridge backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PinnedBridgePayload {
    pub kind: NativeBridgeKind,
    pub android_version: &'static str,
    pub variant: &'static str,
    pub upstream_ref: &'static str,
    pub expected_md5: Option<&'static str>,
    pub expected_sha256: Option<&'static str>,
}

/// Audited Native Bridge backend matrix.
pub const NATIVE_BRIDGE_BACKENDS: &[NativeBridgeBackendMetadata] = &[
    NativeBridgeBackendMetadata {
        kind: NativeBridgeKind::LibNdk,
        library_name: LIBNDK_LIBRARY_NAME,
        supported_android_versions: &["11", "13"],
        supports_arm32: true,
        supports_arm64: true,
        license: LIBNDK_LICENSE,
        is_foss: false,
    },
    NativeBridgeBackendMetadata {
        kind: NativeBridgeKind::LibHoudini,
        library_name: LIBHOUDINI_LIBRARY_NAME,
        supported_android_versions: &["11", "13", "14"],
        supports_arm32: true,
        supports_arm64: true,
        license: LIBHOUDINI_LICENSE,
        is_foss: false,
    },
    NativeBridgeBackendMetadata {
        kind: NativeBridgeKind::Teto,
        library_name: TETO_LIBRARY_NAME,
        supported_android_versions: &["13"],
        supports_arm32: false,
        supports_arm64: true,
        license: TETO_LICENSE,
        is_foss: true,
    },
];

/// Audited upstream pinned releases/commits per backend and Android version.
pub const PINNED_BRIDGE_PAYLOADS: &[PinnedBridgePayload] = &[
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibNdk,
        android_version: "11",
        variant: "libndk-11",
        upstream_ref: LIBNDK_ANDROID11_COMMIT,
        expected_md5: Some(LIBNDK_ANDROID11_EXPECTED_MD5),
        expected_sha256: None,
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibNdk,
        android_version: "13",
        variant: "libndk-13",
        upstream_ref: LIBNDK_ANDROID13_COMMIT,
        expected_md5: Some(LIBNDK_ANDROID13_EXPECTED_MD5),
        expected_sha256: Some(LIBNDK_ANDROID13_EXPECTED_SHA256),
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibHoudini,
        android_version: "11",
        variant: "houdini-wsa11",
        upstream_ref: LIBHOUDINI_ANDROID11_REF,
        expected_md5: Some(LIBHOUDINI_ANDROID11_EXPECTED_MD5),
        expected_sha256: None,
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibHoudini,
        android_version: "13",
        variant: "houdini-hpe14",
        upstream_ref: LIBHOUDINI_ANDROID14_HPE_REF,
        expected_md5: Some(LIBHOUDINI_ANDROID14_HPE_EXPECTED_MD5),
        expected_sha256: Some(LIBHOUDINI_ANDROID14_HPE_EXPECTED_SHA256),
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibHoudini,
        android_version: "13",
        variant: "houdini-chromeos-r130",
        upstream_ref: LIBHOUDINI_ANDROID13_CROS_R130_REF,
        expected_md5: Some(LIBHOUDINI_ANDROID13_CROS_R130_EXPECTED_MD5),
        expected_sha256: Some(LIBHOUDINI_ANDROID13_CROS_R130_EXPECTED_SHA256),
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibHoudini,
        android_version: "13",
        variant: "houdini-hpe-ukw1-250103",
        upstream_ref: LIBHOUDINI_ANDROID14_HPE_UKW1_REF,
        expected_md5: Some(LIBHOUDINI_ANDROID14_HPE_UKW1_EXPECTED_MD5),
        expected_sha256: Some(LIBHOUDINI_ANDROID14_HPE_UKW1_EXPECTED_SHA256),
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibHoudini,
        android_version: "14",
        variant: "houdini-hpe14",
        upstream_ref: LIBHOUDINI_ANDROID14_HPE_REF,
        expected_md5: Some(LIBHOUDINI_ANDROID14_HPE_EXPECTED_MD5),
        expected_sha256: Some(LIBHOUDINI_ANDROID14_HPE_EXPECTED_SHA256),
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::LibHoudini,
        android_version: "14",
        variant: "houdini-hpe-ukw1-250103",
        upstream_ref: LIBHOUDINI_ANDROID14_HPE_UKW1_REF,
        expected_md5: Some(LIBHOUDINI_ANDROID14_HPE_UKW1_EXPECTED_MD5),
        expected_sha256: Some(LIBHOUDINI_ANDROID14_HPE_UKW1_EXPECTED_SHA256),
    },
    PinnedBridgePayload {
        kind: NativeBridgeKind::Teto,
        android_version: "13",
        variant: TETO_ANDROID13_VARIANT,
        upstream_ref: TETO_ANDROID13_VERSION,
        expected_md5: None,
        expected_sha256: Some(TETO_ANDROID13_EXPECTED_SHA256),
    },
];

/// Look up static backend metadata for a recognized [`NativeBridgeKind`].
pub fn backend_metadata(kind: NativeBridgeKind) -> Option<&'static NativeBridgeBackendMetadata> {
    NATIVE_BRIDGE_BACKENDS
        .iter()
        .find(|entry| entry.kind == kind)
}

/// Return audited pinned payload references for `kind`, optionally filtered by Android major version.
pub fn pinned_payloads_for(
    kind: NativeBridgeKind,
    android_version: Option<&str>,
) -> Vec<&'static PinnedBridgePayload> {
    let major = android_version.and_then(android_version_major);
    PINNED_BRIDGE_PAYLOADS
        .iter()
        .filter(|entry| entry.kind == kind && major.is_none_or(|ver| entry.android_version == ver))
        .collect()
}

/// Extract the numeric major component from an Android release string (e.g. `"13.0"` -> `"13"`).
pub fn android_version_major(android_version: &str) -> Option<&str> {
    let trimmed = android_version.trim();
    let major = trimmed.split('.').next()?.trim();
    (!major.is_empty()).then_some(major)
}

/// Return `true` when `kind` supports the given Android version in the backend matrix.
pub fn supports_android_version(kind: NativeBridgeKind, android_version: &str) -> bool {
    let Some(major) = android_version_major(android_version) else {
        return false;
    };
    match kind {
        NativeBridgeKind::None => supports_any_native_bridge_version(major),
        NativeBridgeKind::Other => matches!(major, "11" | "13" | "14"),
        _ => backend_metadata(kind)
            .is_some_and(|meta| meta.supported_android_versions.contains(&major)),
    }
}

/// Return `true` when at least one audited Native Bridge backend supports `android_version`.
pub fn supports_any_native_bridge_version(android_version: &str) -> bool {
    let Some(major) = android_version_major(android_version) else {
        return false;
    };
    NATIVE_BRIDGE_BACKENDS
        .iter()
        .any(|meta| meta.supported_android_versions.contains(&major))
}

/// Parse a boolean-like Android/Waydroid property case-insensitively.
///
/// Matches `"1"`, `"true"`, and `"yes"` (trimmed, ASCII case-insensitive),
/// consistent with `mark-arm-bridge`.
pub fn is_truthy(val: Option<&str>) -> bool {
    matches!(
        val.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("1") | Some("true") | Some("yes")
    )
}

/// Return `true` when `val` explicitly disables a boolean-like Android property
/// (`"0"`, `"false"`, `"no"`, trimmed and ASCII case-insensitive).
pub fn is_zero_or_false(val: Option<&str>) -> bool {
    matches!(
        val.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("0") | Some("false") | Some("no")
    )
}

/// Per-ABI runtime support reported by Android system properties.
///
/// Tracks ARM32 (`armeabi-v7a`, `armeabi`) and ARM64 (`arm64-v8a`) separately.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbiSupport {
    pub x86_64: bool,
    pub x86: bool,
    pub arm64_v8a: bool,
    pub armeabi_v7a: bool,
    pub armeabi: bool,
    pub raw_abilist: Vec<String>,
}

impl AbiSupport {
    pub fn from_abilist(abilist: &str, abilist32: &str, abilist64: &str) -> Self {
        let mut raw = Vec::new();
        for src in [abilist, abilist32, abilist64] {
            for item in src.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                if !raw.iter().any(|existing: &String| existing == item) {
                    raw.push(item.to_string());
                }
            }
        }
        Self {
            x86_64: raw.iter().any(|a| a == "x86_64"),
            x86: raw.iter().any(|a| a == "x86"),
            arm64_v8a: raw.iter().any(|a| a == "arm64-v8a"),
            armeabi_v7a: raw.iter().any(|a| a == "armeabi-v7a"),
            armeabi: raw.iter().any(|a| a == "armeabi"),
            raw_abilist: raw,
        }
    }

    pub fn supports_any_arm32(&self) -> bool {
        self.armeabi_v7a || self.armeabi
    }

    pub fn supports_abi(&self, abi: &str) -> bool {
        match abi.trim() {
            "x86_64" => self.x86_64,
            "x86" => self.x86,
            "arm64-v8a" => self.arm64_v8a,
            "armeabi-v7a" => self.armeabi_v7a,
            "armeabi" => self.armeabi,
            _ => false,
        }
    }
}

/// Return `true` when `flags` contains `target` as a comma- or whitespace-delimited token.
pub fn has_berberis_flag(flags: Option<&str>, target: &str) -> bool {
    flags.is_some_and(|raw| {
        raw.split(|c: char| c == ',' || c.is_ascii_whitespace())
            .any(|token| token == target)
    })
}

/// Complete Native Bridge diagnostic snapshot from a live Android container.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeBridgeStatus {
    pub android_version: Option<String>,
    pub sdk_version: Option<u32>,
    pub bridge_library: Option<String>,
    pub bridge_kind: NativeBridgeKind,
    pub bridge_version: Option<String>,
    pub exec_enabled: bool,
    #[serde(default)]
    pub exec32_enabled: bool,
    #[serde(default)]
    pub exec64_enabled: bool,
    #[serde(default)]
    pub translator_mode: Option<String>,
    #[serde(default)]
    pub berberis_flags: Option<String>,
    pub abis: AbiSupport,
    pub arm64_isa_translation: Option<String>,
    pub arm32_isa_translation: Option<String>,
    pub compatible_with_libndk: bool,
    #[serde(default)]
    pub compatible_with_backend: bool,
    #[serde(default)]
    pub supports_arm32: bool,
    #[serde(default)]
    pub supports_arm64: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_probe: Option<OverlayBridgeProbe>,
    pub issues: Vec<String>,
}

impl NativeBridgeStatus {
    /// True when 32-bit ARM (`armeabi-v7a` / `armeabi`) native bridge execution
    /// is supported by the active backend and configured with its 32-bit exec
    /// flag, ABI list entry, and `x86` ISA mapping.
    pub fn arm32_ready(&self) -> bool {
        self.bridge_kind != NativeBridgeKind::None
            && self.supports_arm32
            && self.exec32_enabled
            && self.abis.supports_any_arm32()
            && self.arm32_isa_translation.as_deref() == Some("x86")
    }

    /// True when 64-bit ARM (`arm64-v8a`) native bridge execution is supported by
    /// the active backend and configured with its expected exec flags, ABI list
    /// entry, and `x86_64` ISA mapping.
    ///
    /// Note: `Teto` (`libberberis_arm64.so`) does not use `binfmt_misc` and
    /// requires `ro.enable.native.bridge.exec=0`, `exec64=0`,
    /// `ro.berberis.flags` containing `android-mmap-noreserve`, and no 32-bit
    /// ARM ABIs (`armeabi-v7a`/`armeabi`) in `ro.product.cpu.abilist`, whereas
    /// `LibNdk`, `LibHoudini`, and `Other` require `exec64` to be enabled.
    pub fn arm64_ready(&self) -> bool {
        if self.bridge_kind == NativeBridgeKind::None || !self.supports_arm64 {
            return false;
        }
        let backend_ok = match self.bridge_kind {
            NativeBridgeKind::Teto => {
                !self.exec32_enabled
                    && !self.exec64_enabled
                    && has_berberis_flag(
                        self.berberis_flags.as_deref(),
                        TETO_REQUIRED_BERBERIS_FLAG,
                    )
                    && !self.abis.armeabi_v7a
                    && !self.abis.armeabi
            }
            _ => self.exec64_enabled,
        };
        backend_ok && self.abis.arm64_v8a && self.arm64_isa_translation.as_deref() == Some("x86_64")
    }

    /// True when the bridge property is active AND at least one ARM ABI path
    /// (ARM32 or ARM64) is fully ready.
    pub fn is_active(&self) -> bool {
        self.arm32_ready() || self.arm64_ready()
    }

    /// Evaluate compatibility from collected Android properties (pure function).
    pub fn from_properties(props: &HashMap<String, String>) -> Self {
        let get = |k: &str| {
            props
                .get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let get_first = |keys: &[&str]| {
            keys.iter()
                .filter_map(|k| props.get(*k))
                .map(|v| v.trim())
                .find(|v| !v.is_empty())
                .unwrap_or("")
        };

        let android_version = get("ro.build.version.release");
        let sdk_version = get("ro.build.version.sdk").and_then(|v| v.parse::<u32>().ok());
        let bridge_library = get("ro.dalvik.vm.native.bridge");
        let bridge_kind = bridge_library
            .as_deref()
            .map(NativeBridgeKind::from_property)
            .unwrap_or(NativeBridgeKind::None);
        let bridge_version = get("ro.ndk_translation.version");
        let exec32_prop = get("ro.enable.native.bridge.exec");
        let exec32_vendor_prop = get("ro.vendor.enable.native.bridge.exec");
        let exec64_prop = get("ro.enable.native.bridge.exec64");
        let exec64_vendor_prop = get("ro.vendor.enable.native.bridge.exec64");
        let exec32_primary = is_truthy(exec32_prop.as_deref());
        let exec32_vendor = is_truthy(exec32_vendor_prop.as_deref());
        let exec64_primary = is_truthy(exec64_prop.as_deref());
        let exec64_vendor = is_truthy(exec64_vendor_prop.as_deref());
        // Android init binfmt_misc triggers watch `ro.enable.native.bridge.exec[64]=1`,
        // not `ro.vendor.enable.native.bridge.exec[64]=1` alone. Under `Teto`, either
        // property being truthy violates its exec=0 invariant.
        let (exec32_enabled, exec64_enabled) = match bridge_kind {
            NativeBridgeKind::Teto => (
                exec32_primary || exec32_vendor,
                exec64_primary || exec64_vendor,
            ),
            _ => (exec32_primary, exec64_primary),
        };
        let exec_enabled = exec32_enabled || exec64_enabled;
        let translator_mode = get("ndk_translation.mode");
        let berberis_flags = get("ro.berberis.flags");

        let abis = AbiSupport::from_abilist(
            get_first(&[
                "ro.product.cpu.abilist",
                "ro.system.product.cpu.abilist",
                "ro.vendor.product.cpu.abilist",
                "ro.odm.product.cpu.abilist",
            ]),
            get_first(&[
                "ro.product.cpu.abilist32",
                "ro.system.product.cpu.abilist32",
                "ro.vendor.product.cpu.abilist32",
                "ro.odm.product.cpu.abilist32",
            ]),
            get_first(&[
                "ro.product.cpu.abilist64",
                "ro.system.product.cpu.abilist64",
                "ro.vendor.product.cpu.abilist64",
                "ro.odm.product.cpu.abilist64",
            ]),
        );
        let arm64_isa_translation = get("ro.dalvik.vm.isa.arm64");
        let arm32_isa_translation = get("ro.dalvik.vm.isa.arm");

        let supports_arm32 = bridge_kind.supports_arm32();
        let supports_arm64 = bridge_kind.supports_arm64();
        let compatible_with_libndk = android_version
            .as_deref()
            .is_some_and(|ver| supports_android_version(NativeBridgeKind::LibNdk, ver));
        let compatible_with_backend = android_version
            .as_deref()
            .is_some_and(|ver| supports_android_version(bridge_kind, ver));

        let mut issues = Vec::new();
        if !compatible_with_backend {
            match bridge_kind {
                NativeBridgeKind::LibNdk => issues.push(format!(
                    "Android version {:?} has no pinned libndk payload in audited waydroid_script commit {}",
                    android_version, WAYDROID_SCRIPT_PINNED_COMMIT
                )),
                NativeBridgeKind::None => issues.push(format!(
                    "Android version {:?} has no audited Native Bridge backend in the 11/13/14 matrix",
                    android_version
                )),
                other => issues.push(format!(
                    "Android version {:?} is not supported by Native Bridge backend {:?}",
                    android_version, other
                )),
            }
        }
        if bridge_kind == NativeBridgeKind::None {
            issues.push(
                "Native Bridge is not configured (ro.dalvik.vm.native.bridge unset)".to_string(),
            );
        } else if bridge_kind == NativeBridgeKind::Teto {
            if exec32_enabled
                || exec32_prop
                    .as_deref()
                    .is_some_and(|v| !is_zero_or_false(Some(v)))
                || exec32_vendor_prop
                    .as_deref()
                    .is_some_and(|v| !is_zero_or_false(Some(v)))
            {
                issues.push(
                    "teto (libberberis_arm64.so) requires ro.enable.native.bridge.exec=0 (non-zero 32-bit exec is misconfigured)"
                        .to_string(),
                );
            }
            if exec64_enabled
                || exec64_prop
                    .as_deref()
                    .is_some_and(|v| !is_zero_or_false(Some(v)))
                || exec64_vendor_prop
                    .as_deref()
                    .is_some_and(|v| !is_zero_or_false(Some(v)))
            {
                issues.push(
                    "teto (libberberis_arm64.so) requires ro.enable.native.bridge.exec64=0 (non-zero 64-bit exec64 is misconfigured)"
                        .to_string(),
                );
            }
            if !abis.arm64_v8a {
                issues.push("arm64-v8a missing from ro.product.cpu.abilist/abilist64".to_string());
            }
            if abis.supports_any_arm32() {
                issues.push(format!(
                    "Active Native Bridge ({:?}) is ARM64-only and cannot execute 32-bit ARM ABIs in ro.product.cpu.abilist",
                    bridge_kind
                ));
            }
            if abis.arm64_v8a && arm64_isa_translation.as_deref() != Some("x86_64") {
                issues.push("ro.dalvik.vm.isa.arm64 should be 'x86_64'".to_string());
            }
            if !has_berberis_flag(berberis_flags.as_deref(), TETO_REQUIRED_BERBERIS_FLAG) {
                issues.push(format!(
                    "teto (libberberis_arm64.so) requires ro.berberis.flags to include '{TETO_REQUIRED_BERBERIS_FLAG}'"
                ));
            }
        } else {
            if !exec_enabled {
                issues.push(
                    "Native Bridge exec property is disabled (ro.enable.native.bridge.exec!=1)"
                        .to_string(),
                );
            } else {
                if supports_arm32 && abis.supports_any_arm32() && !exec32_enabled {
                    issues.push(
                        "32-bit Native Bridge exec property is disabled (ro.enable.native.bridge.exec!=1)"
                            .to_string(),
                    );
                }
                if supports_arm64 && abis.arm64_v8a && !exec64_enabled {
                    issues.push(
                        "64-bit Native Bridge exec property is disabled (ro.enable.native.bridge.exec64!=1)"
                            .to_string(),
                    );
                }
            }
            if exec32_vendor && !exec32_primary {
                issues.push(
                    "ro.vendor.enable.native.bridge.exec=1 is set without ro.enable.native.bridge.exec=1; init binfmt_misc triggers require ro.enable.native.bridge.exec=1"
                        .to_string(),
                );
            }
            if exec64_vendor && !exec64_primary {
                issues.push(
                    "ro.vendor.enable.native.bridge.exec64=1 is set without ro.enable.native.bridge.exec64=1; init binfmt_misc triggers require ro.enable.native.bridge.exec64=1"
                        .to_string(),
                );
            }
            if bridge_kind == NativeBridgeKind::LibNdk
                && abis.supports_any_arm32()
                && translator_mode
                    .as_deref()
                    .is_some_and(|mode| mode.eq_ignore_ascii_case("light-translate-or-interpret"))
            {
                issues.push(
                    "ndk_translation.mode=light-translate-or-interpret triggers SIGABRT in 32-bit lib/libndk_translation.so when ARM32 is enabled; use 'interpret-only' for cross-bitness compatibility"
                        .to_string(),
                );
            }
            if supports_arm64 && !abis.arm64_v8a {
                issues.push("arm64-v8a missing from ro.product.cpu.abilist/abilist64".to_string());
            }
            if supports_arm32 && !abis.armeabi_v7a {
                issues
                    .push("armeabi-v7a missing from ro.product.cpu.abilist/abilist32".to_string());
            }
            if !supports_arm32 && abis.supports_any_arm32() {
                issues.push(format!(
                    "Active Native Bridge ({:?}) is ARM64-only and cannot execute 32-bit ARM ABIs in ro.product.cpu.abilist",
                    bridge_kind
                ));
            }
            if supports_arm64
                && abis.arm64_v8a
                && arm64_isa_translation.as_deref() != Some("x86_64")
            {
                issues.push("ro.dalvik.vm.isa.arm64 should be 'x86_64'".to_string());
            }
            if supports_arm32
                && abis.supports_any_arm32()
                && arm32_isa_translation.as_deref() != Some("x86")
            {
                issues.push("ro.dalvik.vm.isa.arm should be 'x86'".to_string());
            }
        }

        Self {
            android_version,
            sdk_version,
            bridge_library,
            bridge_kind,
            bridge_version,
            exec_enabled,
            exec32_enabled,
            exec64_enabled,
            translator_mode,
            berberis_flags,
            abis,
            arm64_isa_translation,
            arm32_isa_translation,
            compatible_with_libndk,
            compatible_with_backend,
            supports_arm32,
            supports_arm64,
            overlay_probe: None,
            issues,
        }
    }
}

/// Property keys queried to inspect ARM Native Bridge status.
pub const NATIVE_BRIDGE_PROP_KEYS: &[&str] = &[
    "ro.build.version.release",
    "ro.build.version.sdk",
    "ro.dalvik.vm.native.bridge",
    "ro.ndk_translation.version",
    "ro.enable.native.bridge.exec",
    "ro.enable.native.bridge.exec64",
    "ro.vendor.enable.native.bridge.exec",
    "ro.vendor.enable.native.bridge.exec64",
    "ro.product.cpu.abilist",
    "ro.product.cpu.abilist32",
    "ro.product.cpu.abilist64",
    "ro.system.product.cpu.abilist",
    "ro.system.product.cpu.abilist32",
    "ro.system.product.cpu.abilist64",
    "ro.vendor.product.cpu.abilist",
    "ro.vendor.product.cpu.abilist32",
    "ro.vendor.product.cpu.abilist64",
    "ro.odm.product.cpu.abilist",
    "ro.odm.product.cpu.abilist32",
    "ro.odm.product.cpu.abilist64",
    "ro.dalvik.vm.isa.arm",
    "ro.dalvik.vm.isa.arm64",
    "persist.sys.nativebridge",
    "ndk_translation.mode",
    "ro.berberis.flags",
];

/// Query a live [`WaydroidCli`] instance and return its [`NativeBridgeStatus`].
pub async fn detect_native_bridge(cli: &dyn WaydroidCli) -> WaydroidResult<NativeBridgeStatus> {
    let mut props = HashMap::new();
    for key in NATIVE_BRIDGE_PROP_KEYS {
        if let Some(value) = cli.get_prop(key).await? {
            props.insert((*key).to_string(), value);
        }
    }
    Ok(NativeBridgeStatus::from_properties(&props))
}

/// Query a [`WaydroidAdapterTrait`] instance and return its [`NativeBridgeStatus`].
pub async fn detect_native_bridge_with_adapter(
    adapter: &dyn WaydroidAdapterTrait,
) -> WaydroidResult<NativeBridgeStatus> {
    let mut props = HashMap::new();
    for key in NATIVE_BRIDGE_PROP_KEYS {
        if let Some(value) = adapter.get_prop(key).await? {
            props.insert((*key).to_string(), value);
        }
    }
    Ok(NativeBridgeStatus::from_properties(&props))
}

/// ELF bitness class parsed from a binary header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElfClass {
    Elf32,
    Elf64,
}

/// ELF target machine parsed from `e_machine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElfMachine {
    X86,
    X86_64,
    Arm,
    Aarch64,
    Other(u16),
}

/// Summary of the first 20 bytes of an ELF binary header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElfHeaderInfo {
    pub class: ElfClass,
    pub little_endian: bool,
    pub machine: ElfMachine,
}

impl ElfHeaderInfo {
    /// True when the ELF matches an x86_64 host-native 64-bit shared library.
    pub fn is_x86_64(self) -> bool {
        self.little_endian && self.class == ElfClass::Elf64 && self.machine == ElfMachine::X86_64
    }

    /// True when the ELF matches an x86 32-bit shared library.
    pub fn is_x86_32(self) -> bool {
        self.little_endian && self.class == ElfClass::Elf32 && self.machine == ElfMachine::X86
    }
}

/// Parse an ELF header slice (requires at least 20 bytes) without allocations or panics.
pub fn inspect_elf_header(header: &[u8]) -> Option<ElfHeaderInfo> {
    if header.len() < 20 || &header[0..4] != b"\x7fELF" {
        return None;
    }
    let class = match header[4] {
        1 => ElfClass::Elf32,
        2 => ElfClass::Elf64,
        _ => return None,
    };
    let little_endian = match header[5] {
        1 => true,
        2 => false,
        _ => return None,
    };
    let raw_machine = if little_endian {
        u16::from_le_bytes([header[18], header[19]])
    } else {
        u16::from_be_bytes([header[18], header[19]])
    };
    let machine = match raw_machine {
        3 => ElfMachine::X86,
        40 => ElfMachine::Arm,
        62 => ElfMachine::X86_64,
        183 => ElfMachine::Aarch64,
        other => ElfMachine::Other(other),
    };
    Some(ElfHeaderInfo {
        class,
        little_endian,
        machine,
    })
}

/// Read the first 20 bytes of `path` and inspect its ELF header, if any.
pub fn probe_elf_file(path: &Path) -> std::io::Result<Option<ElfHeaderInfo>> {
    let mut file = std::fs::File::open(path)?;
    let mut buf = [0u8; 20];
    let n = file.read(&mut buf)?;
    Ok(inspect_elf_header(&buf[..n]))
}

/// Recognized x86_64 host CPU vendors parsed from `/proc/cpuinfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostCpuVendor {
    Intel,
    Amd,
    Hygon,
    Unknown(String),
}

impl Default for HostCpuVendor {
    fn default() -> Self {
        Self::Unknown(String::new())
    }
}

impl HostCpuVendor {
    /// Parse a Linux `/proc/cpuinfo` `vendor_id` string.
    pub fn from_vendor_id(vendor_id: &str) -> Self {
        match vendor_id.trim() {
            "GenuineIntel" => Self::Intel,
            "AuthenticAMD" => Self::Amd,
            "HygonGenuine" => Self::Hygon,
            other => Self::Unknown(other.to_string()),
        }
    }
}

/// Host x86_64 CPU metadata and ISA feature flags parsed from `/proc/cpuinfo`.
///
/// Strictly decoupled from Android APK ABI detection; captures only host
/// processor characteristics relevant to ARM-to-x86_64 Native Bridge binary
/// translation compatibility and licensing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostCpuInfo {
    pub vendor: HostCpuVendor,
    pub model_name: Option<String>,
    pub cpu_family: Option<u32>,
    pub hypervisor: bool,
    pub flags: BTreeSet<String>,
}

impl HostCpuInfo {
    /// Return `true` when the parsed CPU advertised the given Linux `/proc/cpuinfo` flag.
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags.contains(flag)
    }

    /// Evaluate host x86_64 ISA readiness and backend licensing/compatibility notes
    /// for `kind` (and whether 32-bit ARM translation is required).
    pub fn check_backend_isa(&self, kind: NativeBridgeKind, require_arm32: bool) -> Vec<String> {
        if kind == NativeBridgeKind::None {
            return Vec::new();
        }

        let mut notes = Vec::new();

        let missing_baseline: Vec<&str> = ["ssse3", "sse4_1", "sse4_2", "popcnt"]
            .into_iter()
            .filter(|flag| !self.has_flag(flag))
            .collect();
        if !missing_baseline.is_empty() {
            notes.push(format!(
                "Host CPU lacks mandatory baseline ISA flags for {:?} ({}); translation may crash with SIGILL",
                kind,
                missing_baseline.join(", ")
            ));
        }

        if kind == NativeBridgeKind::LibNdk && require_arm32 && !self.has_flag("movbe") {
            notes.push(
                "Host CPU lacks 'movbe' required by 32-bit lib/libndk_translation.so (ARM32); ARM32 translation may crash with SIGILL"
                    .to_string(),
            );
        }

        if kind == NativeBridgeKind::LibNdk && matches!(self.vendor, HostCpuVendor::Intel) {
            notes.push(format!(
                "libndk_translation is governed by {LIBNDK_LICENSE} (AMD-only license terms) and is not licensed for Intel host CPUs; use FOSS teto (libberberis_arm64.so) under MAI's Teto-only ARM64 policy"
            ));
        }

        if kind == NativeBridgeKind::Teto {
            if !self.has_flag("bmi2") {
                notes.push(
                    "Host CPU lacks BMI2; teto (libberberis_arm64.so) benefits from fast hardware BMI2 (e.g. AMD Zen 3+ / Intel Haswell+)"
                        .to_string(),
                );
            } else if matches!(self.vendor, HostCpuVendor::Amd)
                && self.cpu_family.is_some_and(|family| family < 25)
            {
                notes.push(format!(
                    "AMD CPU family {} (pre-Zen 3) uses microcoded BMI2; teto (libberberis_arm64.so) benefits from AMD Zen 3+ (family >= 25) fast hardware BMI2",
                    self.cpu_family.unwrap_or_default()
                ));
            }
        }

        notes
    }

    /// Return `true` when the host CPU satisfies the mandatory baseline ISA
    /// (`ssse3`, `sse4_1`, `sse4_2`, `popcnt`) required by all ARM translators.
    pub fn has_mandatory_bridge_isa(&self) -> bool {
        ["ssse3", "sse4_1", "sse4_2", "popcnt"]
            .into_iter()
            .all(|flag| self.has_flag(flag))
    }

    /// Select the sole active ARM64 Native Bridge backend (Teto on Android 13).
    ///
    /// Returns [`NativeBridgeKind::None`] when mandatory baseline ISA flags are missing
    /// or when the guest Android version is not supported by Teto.
    pub fn recommended_arm64_backend(&self, android_version: &str) -> NativeBridgeKind {
        if !self.has_mandatory_bridge_isa() {
            return NativeBridgeKind::None;
        }
        match android_version.trim() {
            "13" => NativeBridgeKind::Teto,
            _ => NativeBridgeKind::None,
        }
    }

    /// ARM32 fallback is disabled under MAI's Teto-only ARM64 policy.
    pub fn recommended_arm32_fallback(&self, _android_version: &str) -> NativeBridgeKind {
        NativeBridgeKind::None
    }
}

/// Parse the first CPU stanza of Linux `/proc/cpuinfo` into a [`HostCpuInfo`] snapshot.
pub fn parse_proc_cpuinfo(content: &str) -> HostCpuInfo {
    let mut info = HostCpuInfo::default();
    let mut saw_field = false;
    let mut saw_vendor = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if saw_field {
                break;
            }
            continue;
        }
        let Some((raw_key, raw_val)) = trimmed.split_once(':') else {
            continue;
        };
        saw_field = true;
        let key = raw_key.trim();
        let val = raw_val.trim();
        if key.eq_ignore_ascii_case("vendor_id") && !saw_vendor {
            info.vendor = HostCpuVendor::from_vendor_id(val);
            saw_vendor = true;
        } else if key.eq_ignore_ascii_case("model name") && info.model_name.is_none() {
            if !val.is_empty() {
                info.model_name = Some(val.to_string());
            }
        } else if key.eq_ignore_ascii_case("cpu family") && info.cpu_family.is_none() {
            info.cpu_family = val.parse::<u32>().ok();
        } else if key.eq_ignore_ascii_case("flags") && info.flags.is_empty() {
            for flag in val.split_ascii_whitespace() {
                info.flags.insert(flag.to_string());
            }
            info.hypervisor = info.flags.contains("hypervisor");
        }
    }

    info
}

/// Read and parse `/proc/cpuinfo` from the local Linux host.
///
/// Returns [`HostCpuInfo::default()`] when `/proc/cpuinfo` cannot be read.
pub fn read_host_cpu_info() -> HostCpuInfo {
    match std::fs::read_to_string("/proc/cpuinfo") {
        Ok(content) => parse_proc_cpuinfo(&content),
        Err(_) => HostCpuInfo::default(),
    }
}

/// On-disk Waydroid overlay sanity inspection for Native Bridge libraries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayBridgeProbe {
    pub overlay_present: bool,
    pub mount_overlays_enabled: Option<bool>,
    pub detected_kinds: Vec<NativeBridgeKind>,
    pub arm32_library_valid: bool,
    pub arm64_library_valid: bool,
    pub conflicts: Vec<String>,
    pub issues: Vec<String>,
}

/// Inspect `<waydroid_dir>/overlay/system` and `waydroid.cfg` on disk for Native Bridge sanity.
pub fn probe_overlay_bridge(waydroid_dir: &Path) -> OverlayBridgeProbe {
    let overlay_system = waydroid_dir.join("overlay").join("system");
    let cfg_path = waydroid_dir.join("waydroid.cfg");

    let mount_overlays_enabled = std::fs::read_to_string(&cfg_path).ok().and_then(|cfg| {
        let mut in_waydroid = false;
        for line in cfg.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_waydroid = trimmed.eq_ignore_ascii_case("[waydroid]");
            } else if in_waydroid
                && let Some((k, v)) = trimmed.split_once('=')
                && k.trim() == "mount_overlays"
            {
                return Some(is_truthy(Some(v)));
            }
        }
        None
    });

    if !overlay_system.is_dir() {
        return OverlayBridgeProbe {
            overlay_present: false,
            mount_overlays_enabled,
            ..Default::default()
        };
    }

    let candidates: &[(NativeBridgeKind, &str, bool)] = &[
        (NativeBridgeKind::LibNdk, "lib/libndk_translation.so", false),
        (
            NativeBridgeKind::LibNdk,
            "lib64/libndk_translation.so",
            true,
        ),
        (NativeBridgeKind::LibHoudini, "lib/libhoudini.so", false),
        (NativeBridgeKind::LibHoudini, "lib64/libhoudini.so", true),
        (NativeBridgeKind::Teto, "lib64/libberberis_arm64.so", true),
    ];

    let mut detected_kinds = Vec::new();
    let mut arm32_library_valid = false;
    let mut arm64_library_valid = false;
    let mut issues = Vec::new();
    let mut present_paths = Vec::new();

    for &(kind, rel, is_64) in candidates {
        let full = overlay_system.join(rel);
        if full.is_file() {
            present_paths.push(rel.to_string());
            if !detected_kinds.contains(&kind) {
                detected_kinds.push(kind);
            }
            match probe_elf_file(&full) {
                Ok(Some(elf)) if is_64 && elf.is_x86_64() => arm64_library_valid = true,
                Ok(Some(elf)) if !is_64 && elf.is_x86_32() => arm32_library_valid = true,
                Ok(Some(elf)) => issues.push(format!(
                    "Overlay library {rel} has unexpected ELF header ({:?}, {:?})",
                    elf.class, elf.machine
                )),
                Ok(None) => issues.push(format!("Overlay library {rel} is not a valid ELF binary")),
                Err(err) => issues.push(format!("Could not read overlay library {rel}: {err}")),
            }
        }
    }

    let mut conflicts = Vec::new();
    if detected_kinds.len() > 1 {
        conflicts = present_paths;
        issues.push(format!(
            "Multiple conflicting Native Bridge overlays present: {:?}",
            detected_kinds
        ));
    }
    if !detected_kinds.is_empty() && mount_overlays_enabled == Some(false) {
        issues.push(
            "waydroid.cfg sets mount_overlays=False while Native Bridge overlay exists".to_string(),
        );
    }

    OverlayBridgeProbe {
        overlay_present: true,
        mount_overlays_enabled,
        detected_kinds,
        arm32_library_valid,
        arm64_library_valid,
        conflicts,
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::is_broker_get_prop_allowlisted;

    #[test]
    fn broker_allowlist_covers_every_native_bridge_prop_key() {
        for key in NATIVE_BRIDGE_PROP_KEYS {
            assert!(
                is_broker_get_prop_allowlisted(key),
                "NATIVE_BRIDGE_PROP_KEYS entry '{key}' is missing from BROKER_GET_PROP_ALLOWLIST"
            );
        }
    }

    #[test]
    fn detects_vanilla_x86_64_without_native_bridge() {
        let mut props = HashMap::new();
        props.insert("ro.build.version.release".into(), "13".into());
        props.insert("ro.build.version.sdk".into(), "33".into());
        props.insert("ro.product.cpu.abilist".into(), "x86_64,x86".into());

        let status = NativeBridgeStatus::from_properties(&props);
        assert_eq!(status.bridge_kind, NativeBridgeKind::None);
        assert!(!status.is_active());
        assert!(!status.arm32_ready());
        assert!(!status.arm64_ready());
        assert!(!status.supports_arm32);
        assert!(!status.supports_arm64);
        assert!(!status.exec32_enabled);
        assert!(!status.exec64_enabled);
        assert!(status.translator_mode.is_none());
        assert!(status.compatible_with_libndk);
        assert!(status.compatible_with_backend);
        assert!(status.abis.x86_64);
        assert!(status.abis.x86);
        assert!(!status.abis.arm64_v8a);
        assert!(!status.abis.supports_any_arm32());
    }

    #[test]
    fn detects_active_libndk_android13_arm32_and_arm64_separately() {
        let mut props = HashMap::new();
        props.insert("ro.build.version.release".into(), "13".into());
        props.insert("ro.build.version.sdk".into(), "33".into());
        props.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        props.insert("ro.ndk_translation.version".into(), "0.2.3".into());
        props.insert("ro.enable.native.bridge.exec".into(), "1".into());
        props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi".into(),
        );
        props.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
        props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());
        props.insert("ndk_translation.mode".into(), "interpret-only".into());

        let status = NativeBridgeStatus::from_properties(&props);
        assert_eq!(status.bridge_kind, NativeBridgeKind::LibNdk);
        assert!(status.supports_arm32);
        assert!(status.supports_arm64);
        assert!(status.compatible_with_backend);
        assert!(status.is_active());
        assert!(status.exec32_enabled);
        assert!(status.exec64_enabled);
        assert!(status.arm32_ready());
        assert!(status.arm64_ready());
        assert_eq!(status.translator_mode.as_deref(), Some("interpret-only"));
        assert!(status.abis.arm64_v8a);
        assert!(status.abis.armeabi_v7a);
        assert!(status.abis.armeabi);
        assert!(
            status.issues.is_empty(),
            "unexpected issues: {:?}",
            status.issues
        );
    }

    #[test]
    fn flags_libndk_light_translate_mode_when_arm32_enabled() {
        let mut props = HashMap::new();
        props.insert("ro.build.version.release".into(), "13".into());
        props.insert("ro.build.version.sdk".into(), "33".into());
        props.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        props.insert("ro.ndk_translation.version".into(), "0.2.3".into());
        props.insert("ro.enable.native.bridge.exec".into(), "1".into());
        props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi".into(),
        );
        props.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
        props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());
        props.insert(
            "ndk_translation.mode".into(),
            "light-translate-or-interpret".into(),
        );

        let status = NativeBridgeStatus::from_properties(&props);
        assert!(
            status
                .issues
                .iter()
                .any(|i| i.contains("light-translate-or-interpret") && i.contains("SIGABRT")),
            "expected ARM32 SIGABRT issue for light-translate-or-interpret, got: {:?}",
            status.issues
        );

        // When ARM32 is not advertised in abilist, the ARM32 SIGABRT warning must not fire.
        props.insert("ro.product.cpu.abilist".into(), "x86_64,arm64-v8a".into());
        let arm64_only = NativeBridgeStatus::from_properties(&props);
        assert!(
            !arm64_only
                .issues
                .iter()
                .any(|i| i.contains("light-translate-or-interpret")),
            "did not expect ARM32 mode issue without ARM32 ABI, got: {:?}",
            arm64_only.issues
        );
    }

    #[test]
    fn tracks_arm32_and_arm64_readiness_independently_by_exec_flags() {
        // ARM32 enabled via primary exec, ARM64 exec64 disabled
        let mut arm32_only = HashMap::new();
        arm32_only.insert("ro.build.version.release".into(), "13".into());
        arm32_only.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        arm32_only.insert("ro.enable.native.bridge.exec".into(), "1".into());
        arm32_only.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a".into(),
        );
        arm32_only.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
        arm32_only.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());

        let st32 = NativeBridgeStatus::from_properties(&arm32_only);
        assert!(st32.exec32_enabled);
        assert!(!st32.exec64_enabled);
        assert!(st32.arm32_ready());
        assert!(!st32.arm64_ready());
        assert!(st32.is_active());
        assert!(st32.issues.iter().any(|i| i.contains("exec64")));

        // ARM64 enabled via primary exec64, ARM32 exec disabled
        let mut arm64_only = HashMap::new();
        arm64_only.insert("ro.build.version.release".into(), "13".into());
        arm64_only.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        arm64_only.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        arm64_only.insert("ro.product.cpu.abilist".into(), "x86_64,arm64-v8a".into());
        arm64_only.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());

        let st64 = NativeBridgeStatus::from_properties(&arm64_only);
        assert!(!st64.exec32_enabled);
        assert!(st64.exec64_enabled);
        assert!(!st64.arm32_ready());
        assert!(st64.arm64_ready());
        assert!(st64.is_active());

        // Vendor exec properties alone do NOT trigger Android init binfmt_misc rules.
        let mut vendor_only = HashMap::new();
        vendor_only.insert("ro.build.version.release".into(), "13".into());
        vendor_only.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        vendor_only.insert("ro.vendor.enable.native.bridge.exec".into(), "1".into());
        vendor_only.insert("ro.vendor.enable.native.bridge.exec64".into(), "1".into());
        vendor_only.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a".into(),
        );
        vendor_only.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
        vendor_only.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());

        let st_vendor = NativeBridgeStatus::from_properties(&vendor_only);
        assert!(!st_vendor.exec32_enabled);
        assert!(!st_vendor.exec64_enabled);
        assert!(!st_vendor.arm32_ready());
        assert!(!st_vendor.arm64_ready());
        assert!(
            st_vendor
                .issues
                .iter()
                .any(|i| i.contains("ro.vendor.enable.native.bridge.exec=1"))
        );
        assert!(
            st_vendor
                .issues
                .iter()
                .any(|i| i.contains("ro.vendor.enable.native.bridge.exec64=1"))
        );
    }

    #[test]
    fn flags_arm64_only_when_arm32_missing_and_unsupported_android_version() {
        let mut props = HashMap::new();
        props.insert("ro.build.version.release".into(), "14".into());
        props.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libndk_translation.so".into(),
        );
        props.insert("ro.enable.native.bridge.exec".into(), "1".into());
        props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        props.insert("ro.product.cpu.abilist".into(), "x86_64,arm64-v8a".into());
        props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());

        let status = NativeBridgeStatus::from_properties(&props);
        assert!(!status.compatible_with_libndk);
        assert!(!status.compatible_with_backend);
        assert!(status.abis.arm64_v8a);
        assert!(!status.abis.supports_any_arm32());
        assert!(status.arm64_ready());
        assert!(!status.arm32_ready());
        assert!(status.issues.iter().any(|i| i.contains("armeabi-v7a")));
        assert!(status.issues.iter().any(|i| i.contains("Android version")));
    }

    #[test]
    fn detects_teto_android13_as_arm64_only_foss_backend() {
        let mut props = HashMap::new();
        props.insert("ro.build.version.release".into(), "13".into());
        props.insert("ro.build.version.sdk".into(), "33".into());
        props.insert(
            "ro.dalvik.vm.native.bridge".into(),
            "libberberis_arm64.so".into(),
        );
        props.insert("ro.enable.native.bridge.exec".into(), "0".into());
        props.insert("ro.enable.native.bridge.exec64".into(), "0".into());
        props.insert(
            "ro.odm.product.cpu.abilist".into(),
            "x86_64,arm64-v8a,x86".into(),
        );
        props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());
        props.insert("ro.berberis.flags".into(), "android-mmap-noreserve".into());

        let status = NativeBridgeStatus::from_properties(&props);
        assert_eq!(status.bridge_kind, NativeBridgeKind::Teto);
        assert!(!status.supports_arm32);
        assert!(status.supports_arm64);
        assert!(status.compatible_with_backend);
        assert!(!status.exec32_enabled);
        assert!(!status.exec64_enabled);
        assert_eq!(
            status.berberis_flags.as_deref(),
            Some("android-mmap-noreserve")
        );
        assert!(!status.arm32_ready());
        assert!(status.arm64_ready());
        assert!(status.is_active());
        assert!(
            status.issues.is_empty(),
            "valid teto ARM64-only config (exec=0, exec64=0, berberis flags set) must have no issues: {:?}",
            status.issues
        );

        let meta = backend_metadata(NativeBridgeKind::Teto).expect("teto metadata");
        assert_eq!(meta.library_name, "libberberis_arm64.so");
        assert!(!meta.supports_arm32);
        assert!(meta.supports_arm64);
        assert_eq!(meta.license, "Apache-2.0");
        assert!(meta.is_foss);

        let payloads = pinned_payloads_for(NativeBridgeKind::Teto, Some("13"));
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].variant, "teto-a13-v1.0.0");
        assert_eq!(payloads[0].upstream_ref, "1.0.0");
        assert_eq!(
            payloads[0].expected_sha256,
            Some("8a70cd0129ab9a6fedc3c53088ae031e9e3db0797df41e99990463080b085030")
        );

        // Missing or wrong ro.berberis.flags under teto must be flagged and fail arm64_ready().
        let mut missing_flags = props.clone();
        missing_flags.remove("ro.berberis.flags");
        let missing_flags_status = NativeBridgeStatus::from_properties(&missing_flags);
        assert!(!missing_flags_status.arm64_ready());
        assert!(!missing_flags_status.is_active());
        assert!(
            missing_flags_status
                .issues
                .iter()
                .any(|i| i.contains("ro.berberis.flags") && i.contains("android-mmap-noreserve")),
            "expected missing ro.berberis.flags issue, got: {:?}",
            missing_flags_status.issues
        );

        // Multi-token ro.berberis.flags containing android-mmap-noreserve is accepted.
        let mut multi_flags = props.clone();
        multi_flags.insert(
            "ro.berberis.flags".into(),
            "other-flag,android-mmap-noreserve".into(),
        );
        assert!(
            NativeBridgeStatus::from_properties(&multi_flags)
                .issues
                .is_empty()
        );

        // Non-zero exec/exec64 under teto must be flagged as misconfigured and fail arm64_ready().
        let mut nonzero_exec = props.clone();
        nonzero_exec.insert("ro.enable.native.bridge.exec".into(), "1".into());
        nonzero_exec.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        let bad_exec = NativeBridgeStatus::from_properties(&nonzero_exec);
        assert!(!bad_exec.arm64_ready());
        assert!(bad_exec.issues.iter().any(|i| i.contains("exec=0")));
        assert!(bad_exec.issues.iter().any(|i| i.contains("exec64=0")));

        // Advertising armeabi-v7a with teto must flag a diagnostic issue and fail arm64_ready().
        let mut bad_abi_props = props;
        bad_abi_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,x86,arm64-v8a,armeabi-v7a".into(),
        );
        bad_abi_props.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
        let misconfigured = NativeBridgeStatus::from_properties(&bad_abi_props);
        assert!(!misconfigured.supports_arm32);
        assert!(!misconfigured.arm32_ready());
        assert!(!misconfigured.arm64_ready());
        assert!(!misconfigured.is_active());
        assert!(
            misconfigured
                .issues
                .iter()
                .any(|i| i.contains("ARM64-only"))
        );
    }

    #[test]
    fn detects_libhoudini_across_android_11_13_and_14() {
        for version in ["11", "13", "14"] {
            let mut props = HashMap::new();
            props.insert("ro.build.version.release".into(), version.into());
            props.insert("ro.dalvik.vm.native.bridge".into(), "libhoudini.so".into());
            props.insert("ro.enable.native.bridge.exec".into(), "True".into());
            props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
            props.insert(
                "ro.product.cpu.abilist".into(),
                "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi".into(),
            );
            props.insert("ro.dalvik.vm.isa.arm".into(), "x86".into());
            props.insert("ro.dalvik.vm.isa.arm64".into(), "x86_64".into());

            let status = NativeBridgeStatus::from_properties(&props);
            assert_eq!(status.bridge_kind, NativeBridgeKind::LibHoudini);
            assert!(status.compatible_with_backend);
            assert!(status.supports_arm32);
            assert!(status.supports_arm64);
            assert!(status.arm32_ready());
            assert!(status.arm64_ready());
            assert!(
                status.issues.is_empty(),
                "Android {version} libhoudini unexpected issues: {:?}",
                status.issues
            );
        }

        let p11 = pinned_payloads_for(NativeBridgeKind::LibHoudini, Some("11"));
        assert_eq!(p11.len(), 1);
        assert_eq!(p11[0].variant, "houdini-wsa11");
        assert_eq!(
            p11[0].upstream_ref,
            "81f2a51ef539a35aead396ab7fce2adf89f46e88"
        );
        assert_eq!(
            p11[0].expected_md5,
            Some("fbff756612b4144797fbc99eadcb6653")
        );

        let p13 = pinned_payloads_for(NativeBridgeKind::LibHoudini, Some("13"));
        assert_eq!(p13.len(), 3);
        // Android 13 must prioritize houdini-hpe14 (2f8f0886) BEFORE houdini-chromeos-r130 (740353bf).
        assert_eq!(p13[0].variant, "houdini-hpe14");
        assert_eq!(
            p13[0].upstream_ref,
            "2f8f088671182e17e67321e098e8411a3972a628"
        );
        assert_eq!(
            p13[0].expected_md5,
            Some("37fe0899f1e4da7f9a724cca1c1ab1ea")
        );
        assert_eq!(
            p13[0].expected_sha256,
            Some("2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5")
        );
        assert_eq!(p13[1].variant, "houdini-chromeos-r130");
        assert_eq!(
            p13[1].upstream_ref,
            "740353bf4391969902bc80ee2a9258db18481b45"
        );
        assert_eq!(
            p13[1].expected_md5,
            Some("d4824c0c00e8fa9611e1db5124ec61f9")
        );
        assert_eq!(
            p13[1].expected_sha256,
            Some("a1503c46f4836ebaa7ae9b24752fcd0820d2d395ea181b14f75c9919cbae1413")
        );
        assert_eq!(p13[2].variant, "houdini-hpe-ukw1-250103");
        assert_eq!(
            p13[2].upstream_ref,
            "7e21ea3f63bd89e9e8af54e32da41bd8b65c93a1"
        );
        assert_eq!(
            p13[2].expected_sha256,
            Some("2459a1d39ffde2d19ce3d45196f2d92c222f7ba09db2048f26449eb310c3bd84")
        );

        let p14 = pinned_payloads_for(NativeBridgeKind::LibHoudini, Some("14"));
        assert!(p14.iter().any(|p| {
            p.variant == "houdini-hpe-ukw1-250103"
                && p.upstream_ref == "7e21ea3f63bd89e9e8af54e32da41bd8b65c93a1"
                && p.expected_md5 == Some("f8cf5db10e5fdb9b77e98e515a9b08c9")
                && p.expected_sha256
                    == Some("2459a1d39ffde2d19ce3d45196f2d92c222f7ba09db2048f26449eb310c3bd84")
        }));
        assert!(p14.iter().any(|p| {
            p.variant == "houdini-hpe14"
                && p.upstream_ref == "2f8f088671182e17e67321e098e8411a3972a628"
        }));

        let ndk11 = pinned_payloads_for(NativeBridgeKind::LibNdk, Some("11"));
        assert_eq!(
            ndk11[0].upstream_ref,
            "9324a8914b649b885dad6f2bfd14a67e5d1520bf"
        );
        let ndk13 = pinned_payloads_for(NativeBridgeKind::LibNdk, Some("13"));
        assert_eq!(
            ndk13[0].upstream_ref,
            "68734c52556d3d7a6db34c603dd9276915c29f2f"
        );
        assert_eq!(
            ndk13[0].expected_sha256,
            Some("a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0")
        );
    }

    #[test]
    fn parses_proc_cpuinfo_and_checks_backend_isa_and_licensing() {
        let amd_zen3 = "\
processor\t: 0
vendor_id\t: AuthenticAMD
cpu family\t: 25
model name\t: AMD Ryzen 5 5600X 6-Core Processor
flags\t\t: fpu vme ssse3 sse4_1 sse4_2 popcnt movbe avx avx2 bmi2

processor\t: 1
vendor_id\t: GenuineIntel
";
        let zen3 = parse_proc_cpuinfo(amd_zen3);
        assert_eq!(zen3.vendor, HostCpuVendor::Amd);
        assert_eq!(
            zen3.model_name.as_deref(),
            Some("AMD Ryzen 5 5600X 6-Core Processor")
        );
        assert_eq!(zen3.cpu_family, Some(25));
        assert!(!zen3.hypervisor);
        assert!(zen3.has_flag("ssse3"));
        assert!(zen3.has_flag("movbe"));
        assert!(zen3.has_flag("bmi2"));
        assert!(
            zen3.check_backend_isa(NativeBridgeKind::None, true)
                .is_empty()
        );
        assert!(
            zen3.check_backend_isa(NativeBridgeKind::LibNdk, true)
                .is_empty()
        );
        assert!(
            zen3.check_backend_isa(NativeBridgeKind::Teto, false)
                .is_empty()
        );

        let amd_zen2 = "\
processor\t: 0
vendor_id\t: AuthenticAMD
cpu family\t: 23
model name\t: AMD Ryzen 5 3600 6-Core Processor
flags\t\t: fpu ssse3 sse4_1 sse4_2 popcnt movbe bmi2
";
        let zen2 = parse_proc_cpuinfo(amd_zen2);
        let zen2_teto = zen2.check_backend_isa(NativeBridgeKind::Teto, false);
        assert!(
            zen2_teto
                .iter()
                .any(|n| n.contains("Zen 3+") && n.contains("BMI2")),
            "expected pre-Zen 3 BMI2 note, got: {:?}",
            zen2_teto
        );

        let intel_vm = "\
processor\t: 0
vendor_id\t: GenuineIntel
cpu family\t: 6
model name\t: Intel(R) Core(TM) i7
flags\t\t: fpu ssse3 sse4_1 sse4_2 popcnt hypervisor
";
        let intel = parse_proc_cpuinfo(intel_vm);
        assert_eq!(intel.vendor, HostCpuVendor::Intel);
        assert!(intel.hypervisor);
        let intel_ndk_arm32 = intel.check_backend_isa(NativeBridgeKind::LibNdk, true);
        assert!(
            intel_ndk_arm32.iter().any(|n| n.contains("movbe")),
            "expected missing movbe warning for LibNdk ARM32: {:?}",
            intel_ndk_arm32
        );
        assert!(
            intel_ndk_arm32.iter().any(|n| n.contains(LIBNDK_LICENSE)),
            "expected AMD-only license warning on Intel: {:?}",
            intel_ndk_arm32
        );
        assert!(
            intel_ndk_arm32.iter().all(|n| !n.contains("libhoudini")),
            "Teto-only policy must not recommend libhoudini: {:?}",
            intel_ndk_arm32
        );
        assert!(
            intel_ndk_arm32
                .iter()
                .any(|n| n.contains("teto") && n.contains("libberberis_arm64.so")),
            "expected strict Teto-only guidance on Intel: {:?}",
            intel_ndk_arm32
        );
        let intel_ndk_arm64 = intel.check_backend_isa(NativeBridgeKind::LibNdk, false);
        assert!(
            !intel_ndk_arm64.iter().any(|n| n.contains("movbe")),
            "movbe should only be required when require_arm32 is true"
        );
        let intel_teto = intel.check_backend_isa(NativeBridgeKind::Teto, false);
        assert!(
            intel_teto.iter().any(|n| n.contains("BMI2")),
            "expected missing BMI2 note for Teto: {:?}",
            intel_teto
        );

        let hygon = parse_proc_cpuinfo("vendor_id : HygonGenuine\nflags : fpu\n");
        assert_eq!(hygon.vendor, HostCpuVendor::Hygon);
        let hygon_missing = hygon.check_backend_isa(NativeBridgeKind::LibHoudini, false);
        assert!(
            hygon_missing.iter().any(|n| n.contains("ssse3")
                && n.contains("sse4_1")
                && n.contains("sse4_2")
                && n.contains("popcnt")),
            "expected all mandatory baseline flags reported missing: {:?}",
            hygon_missing
        );

        let unknown = parse_proc_cpuinfo("vendor_id : CustomVendor\n");
        assert_eq!(
            unknown.vendor,
            HostCpuVendor::Unknown("CustomVendor".to_string())
        );

        // Smoke-check live /proc/cpuinfo reader does not panic.
        let _host = read_host_cpu_info();
    }

    #[test]
    fn is_truthy_matches_case_insensitively() {
        for truthy in ["1", " 1 ", "true", "TRUE", "True", "yes", "YES", "Yes"] {
            assert!(is_truthy(Some(truthy)), "expected truthy for {truthy:?}");
        }
        for falsy in ["", "0", "false", "no", "off", "maybe"] {
            assert!(!is_truthy(Some(falsy)), "expected falsy for {falsy:?}");
        }
        assert!(!is_truthy(None));
    }

    #[test]
    fn elf_header_and_overlay_probe_validate_bridge_binaries_and_conflicts() {
        let mut elf64_x86_64 = [0u8; 20];
        elf64_x86_64[0..4].copy_from_slice(b"\x7fELF");
        elf64_x86_64[4] = 2; // ELF64
        elf64_x86_64[5] = 1; // little endian
        elf64_x86_64[18..20].copy_from_slice(&62u16.to_le_bytes()); // EM_X86_64
        let parsed64 = inspect_elf_header(&elf64_x86_64).expect("valid ELF64");
        assert!(parsed64.is_x86_64());
        assert!(!parsed64.is_x86_32());

        let mut elf32_x86 = [0u8; 20];
        elf32_x86[0..4].copy_from_slice(b"\x7fELF");
        elf32_x86[4] = 1; // ELF32
        elf32_x86[5] = 1;
        elf32_x86[18..20].copy_from_slice(&3u16.to_le_bytes()); // EM_386
        assert!(inspect_elf_header(&elf32_x86).unwrap().is_x86_32());

        let mut elf64_aarch64 = elf64_x86_64;
        elf64_aarch64[18..20].copy_from_slice(&183u16.to_le_bytes()); // EM_AARCH64
        assert!(!inspect_elf_header(&elf64_aarch64).unwrap().is_x86_64());
        assert!(inspect_elf_header(b"not-an-elf").is_none());

        let dir = tempfile::tempdir().unwrap();
        let sys = dir.path().join("overlay").join("system");
        std::fs::create_dir_all(sys.join("lib64")).unwrap();
        std::fs::write(
            dir.path().join("waydroid.cfg"),
            "[waydroid]\nmount_overlays = True\n",
        )
        .unwrap();
        std::fs::write(sys.join("lib64/libberberis_arm64.so"), elf64_x86_64).unwrap();

        let probe = probe_overlay_bridge(dir.path());
        assert!(probe.overlay_present);
        assert_eq!(probe.mount_overlays_enabled, Some(true));
        assert_eq!(probe.detected_kinds, vec![NativeBridgeKind::Teto]);
        assert!(probe.arm64_library_valid);
        assert!(!probe.arm32_library_valid);
        assert!(probe.conflicts.is_empty());
        assert!(
            probe.issues.is_empty(),
            "unexpected probe issues: {:?}",
            probe.issues
        );

        // Add conflicting libhoudini with bad ELF payload
        std::fs::create_dir_all(sys.join("lib")).unwrap();
        std::fs::write(sys.join("lib/libhoudini.so"), b"HTML 404").unwrap();
        let conflict_probe = probe_overlay_bridge(dir.path());
        assert!(!conflict_probe.conflicts.is_empty());
        assert!(
            conflict_probe
                .issues
                .iter()
                .any(|i| i.contains("conflicting"))
        );
        assert!(
            conflict_probe
                .issues
                .iter()
                .any(|i| i.contains("not a valid ELF"))
        );
    }

    #[test]
    fn host_cpu_recommends_teto_arm64_first_and_independent_arm32_fallback() {
        let amd_zen3 = parse_proc_cpuinfo(
            "vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel name\t: AMD Ryzen 5 5600X\nflags\t\t: ssse3 sse4_1 sse4_2 popcnt movbe avx2 bmi2\n",
        );
        assert!(amd_zen3.has_mandatory_bridge_isa());
        assert_eq!(
            amd_zen3.recommended_arm64_backend("13"),
            NativeBridgeKind::Teto
        );
        assert_eq!(
            amd_zen3.recommended_arm32_fallback("13"),
            NativeBridgeKind::None
        );

        let intel_haswell = parse_proc_cpuinfo(
            "vendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel name\t: Intel Core i7\nflags\t\t: ssse3 sse4_1 sse4_2 popcnt movbe avx2 bmi2\n",
        );
        assert!(intel_haswell.has_mandatory_bridge_isa());
        assert_eq!(
            intel_haswell.recommended_arm64_backend("13"),
            NativeBridgeKind::Teto
        );
        assert_eq!(
            intel_haswell.recommended_arm32_fallback("13"),
            NativeBridgeKind::None
        );

        // Missing mandatory sse4_1 -> fail closed to None
        let old_cpu = parse_proc_cpuinfo(
            "vendor_id\t: GenuineIntel\ncpu family\t: 6\nflags\t\t: ssse3 popcnt\n",
        );
        assert!(!old_cpu.has_mandatory_bridge_isa());
        assert_eq!(
            old_cpu.recommended_arm64_backend("13"),
            NativeBridgeKind::None
        );
        assert_eq!(
            old_cpu.recommended_arm32_fallback("13"),
            NativeBridgeKind::None
        );
    }
}
