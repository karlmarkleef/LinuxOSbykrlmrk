//! Waydroid Version Detection and Compatibility

use crate::error::WaydroidAdapterError;
use crate::model::VersionInfo;

/// Minimum supported Waydroid version
pub const MIN_WAYDROID_VERSION: &str = "1.4.0";

/// Recommended Waydroid version
pub const RECOMMENDED_WAYDROID_VERSION: &str = "1.6.3";

/// Version compatibility matrix
#[derive(Debug, Clone)]
pub struct VersionCompatibility {
    pub min_version: &'static str,
    pub recommended_version: &'static str,
    pub known_good_versions: &'static [&'static str],
    pub known_bad_versions: &'static [&'static str],
}

impl Default for VersionCompatibility {
    fn default() -> Self {
        Self {
            min_version: MIN_WAYDROID_VERSION,
            recommended_version: RECOMMENDED_WAYDROID_VERSION,
            known_good_versions: &[
                "1.6.3", "1.6.2", "1.6.1", "1.6.0", "1.5.2", "1.5.1", "1.5.0",
            ],
            known_bad_versions: &["1.3.x", "1.2.x", "1.1.x", "1.0.x"],
        }
    }
}

/// Check if a version string represents a compatible Waydroid version
pub fn is_version_compatible(version: &str) -> bool {
    let compat = VersionCompatibility::default();

    // Check known bad versions
    for bad in compat.known_bad_versions {
        if version.starts_with(bad.trim_end_matches('x')) {
            return false;
        }
    }

    // Check known good versions
    for good in compat.known_good_versions {
        if version == *good {
            return true;
        }
    }

    // Compare with minimum version
    compare_versions(version, compat.min_version) >= 0
}

/// Compare two semantic version strings
/// Returns: 1 if v1 > v2, 0 if equal, -1 if v1 < v2
pub fn compare_versions(v1: &str, v2: &str) -> i32 {
    let v1_parts: Vec<u32> = v1.split('.').filter_map(|s| s.parse().ok()).collect();
    let v2_parts: Vec<u32> = v2.split('.').filter_map(|s| s.parse().ok()).collect();

    let max_len = v1_parts.len().max(v2_parts.len());
    for i in 0..max_len {
        let p1 = v1_parts.get(i).copied().unwrap_or(0);
        let p2 = v2_parts.get(i).copied().unwrap_or(0);
        match p1.cmp(&p2) {
            std::cmp::Ordering::Greater => return 1,
            std::cmp::Ordering::Less => return -1,
            std::cmp::Ordering::Equal => continue,
        }
    }
    0
}

/// Parse Waydroid version from various output formats
pub fn parse_waydroid_version(output: &str) -> Result<VersionInfo, WaydroidAdapterError> {
    let output = output.trim();

    // Try JSON first
    if output.starts_with('{') {
        return serde_json::from_str(output)
            .map_err(|e| WaydroidAdapterError::VersionParseError(e.to_string()));
    }

    // Parse text formats:
    //   "1.6.3" (upstream `waydroid --version`)
    //   "Waydroid 1.6.3 (Android 13, LineageOS 20)"
    let mut tokens = output.split_whitespace();
    let first = tokens
        .next()
        .ok_or_else(|| WaydroidAdapterError::VersionParseError("No version found".to_string()))?;
    let raw_version = if first.eq_ignore_ascii_case("waydroid") {
        tokens.next().ok_or_else(|| {
            WaydroidAdapterError::VersionParseError("No version found".to_string())
        })?
    } else {
        first
    };
    let version = raw_version
        .strip_prefix('v')
        .unwrap_or(raw_version)
        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    let valid_version = version.split('.').count() >= 2
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    if !valid_version {
        return Err(WaydroidAdapterError::VersionParseError(format!(
            "unrecognized Waydroid version output: {output}"
        )));
    }
    let version = version.to_string();

    let android_version = output
        .split("Android ")
        .nth(1)
        .and_then(|s| s.split(',').next())
        .unwrap_or("unknown")
        .trim()
        .to_string();

    let lineageos_version = output
        .split("LineageOS ")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .map(|s| s.trim().to_string());

    Ok(VersionInfo {
        version,
        android_version,
        lineageos_version,
        build_date: None,
        git_commit: None,
    })
}

/// Get capability requirements for a given Android version
pub fn android_version_capabilities(android_version: &str) -> RuntimeCapabilities {
    let version: u32 = android_version
        .trim()
        .split('.')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut caps = RuntimeCapabilities::default();

    // Android 13+ (Waydroid 1.6+)
    if version >= 13 {
        caps.gpu_acceleration = true;
        caps.hardware_video_decode = true;
        caps.hardware_video_encode = true;
        caps.multi_window = true;
        caps.clipboard_sync = true;
        caps.notification_sync = true;
        caps.file_sharing = true;
    }

    // Android 12+
    if version >= 12 {
        caps.camera = true;
        caps.microphone = true;
        caps.gps = true;
        caps.sensors = true;
    }

    // Android 11+
    if version >= 11 {
        caps.bluetooth = true;
        caps.usb_passthrough = true;
    }

    // Native Bridge backends exist for audited Waydroid Android 11, 13, and 14 images
    // (libndk: 11/13, libhoudini: 11/13/14, teto: 13 ARM64-only).
    caps.native_bridge = crate::native_bridge::supports_any_native_bridge_version(android_version);

    caps
}

/// Resolve runtime capabilities for an Android version combined with an
/// inspected live [`crate::native_bridge::NativeBridgeStatus`], if available.
pub fn android_version_capabilities_with_bridge(
    android_version: &str,
    bridge: Option<&crate::native_bridge::NativeBridgeStatus>,
) -> RuntimeCapabilities {
    let mut caps = android_version_capabilities(android_version);
    if let Some(status) = bridge {
        caps.native_bridge = status.is_active() && status.compatible_with_backend;
    }
    caps
}

/// Runtime capability flags
#[derive(Debug, Clone, Default)]
pub struct RuntimeCapabilities {
    pub gpu_acceleration: bool,
    pub hardware_video_decode: bool,
    pub hardware_video_encode: bool,
    pub camera: bool,
    pub microphone: bool,
    pub gps: bool,
    pub sensors: bool,
    pub bluetooth: bool,
    pub usb_passthrough: bool,
    pub multi_window: bool,
    pub clipboard_sync: bool,
    pub notification_sync: bool,
    pub file_sharing: bool,
    pub native_bridge: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison() {
        assert_eq!(compare_versions("1.6.3", "1.6.2"), 1);
        assert_eq!(compare_versions("1.6.3", "1.6.3"), 0);
        assert_eq!(compare_versions("1.5.0", "1.6.0"), -1);
        assert_eq!(compare_versions("2.0.0", "1.9.9"), 1);
        assert_eq!(compare_versions("1.10.0", "1.9.0"), 1);
    }

    #[test]
    fn version_compatibility() {
        assert!(is_version_compatible("1.6.3"));
        assert!(is_version_compatible("1.5.0"));
        assert!(is_version_compatible("1.4.0"));
        assert!(!is_version_compatible("1.3.9"));
        assert!(!is_version_compatible("1.2.0"));
    }

    #[test]
    fn parse_version_text() {
        let output = "Waydroid 1.6.3 (Android 13, LineageOS 20)";
        let version = parse_waydroid_version(output).unwrap();
        assert_eq!(version.version, "1.6.3");
        assert_eq!(version.android_version, "13");
        assert_eq!(version.lineageos_version, Some("20".to_string()));

        let bare = parse_waydroid_version("1.5.1\n").unwrap();
        assert_eq!(bare.version, "1.5.1");
        assert!(parse_waydroid_version("error: invalid option").is_err());
    }

    #[test]
    fn android_capabilities() {
        let caps13 = android_version_capabilities("13");
        assert!(caps13.gpu_acceleration);
        assert!(caps13.multi_window);
        assert!(caps13.native_bridge);

        let caps11 = android_version_capabilities("11");
        assert!(caps11.bluetooth);
        assert!(caps11.usb_passthrough);
        assert!(!caps11.multi_window);
        assert!(caps11.native_bridge);

        let caps14 = android_version_capabilities("14");
        assert!(caps14.native_bridge);

        let caps12 = android_version_capabilities("12");
        assert!(!caps12.native_bridge);

        let caps10 = android_version_capabilities("10");
        assert!(!caps10.native_bridge);
    }

    #[test]
    fn android_capabilities_with_bridge_reflects_live_status() {
        use crate::native_bridge::NativeBridgeStatus;
        use std::collections::HashMap;

        let mut vanilla_props = HashMap::new();
        vanilla_props.insert("ro.build.version.release".into(), "13".into());
        vanilla_props.insert("ro.product.cpu.abilist".into(), "x86_64,x86".into());
        let vanilla = NativeBridgeStatus::from_properties(&vanilla_props);
        let caps_vanilla = android_version_capabilities_with_bridge("13", Some(&vanilla));
        assert!(!caps_vanilla.native_bridge);

        let mut teto_props = HashMap::new();
        teto_props.insert("ro.build.version.release".into(), "13".into());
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
        let teto = NativeBridgeStatus::from_properties(&teto_props);
        let caps_teto = android_version_capabilities_with_bridge("13", Some(&teto));
        assert!(caps_teto.native_bridge);

        let mut missing_flags_teto_props = teto_props.clone();
        missing_flags_teto_props.remove("ro.berberis.flags");
        let missing_flags_teto = NativeBridgeStatus::from_properties(&missing_flags_teto_props);
        assert!(
            !android_version_capabilities_with_bridge("13", Some(&missing_flags_teto))
                .native_bridge
        );

        let mut arm32_teto_props = teto_props.clone();
        arm32_teto_props.insert(
            "ro.product.cpu.abilist".into(),
            "x86_64,arm64-v8a,x86,armeabi-v7a".into(),
        );
        let arm32_teto = NativeBridgeStatus::from_properties(&arm32_teto_props);
        assert!(!android_version_capabilities_with_bridge("13", Some(&arm32_teto)).native_bridge);

        let mut bad_teto_props = teto_props;
        bad_teto_props.insert("ro.enable.native.bridge.exec64".into(), "1".into());
        let bad_teto = NativeBridgeStatus::from_properties(&bad_teto_props);
        let caps_bad_teto = android_version_capabilities_with_bridge("13", Some(&bad_teto));
        assert!(!caps_bad_teto.native_bridge);
    }
}
