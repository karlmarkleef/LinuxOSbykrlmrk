//! Application metadata and icon handling

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use base64::Engine as _;
use serde::{Deserialize, Serialize};

use super::{AppMetadata, MaiError};

/// Values parsed from an `AndroidManifest.xml`:
/// `(package, activity, version_name, version_code, label, icon_name,
/// permissions, min_sdk, target_sdk)`.
type ParsedAndroidManifest = (
    String,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<Vec<String>>,
    Option<i32>,
    Option<i32>,
);

/// Extended application metadata with additional fields
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtendedAppMetadata {
    #[serde(flatten)]
    pub base: super::AppMetadata,

    // Additional Mark Linux specific fields
    pub window_behavior: WindowBehavior,
    pub resource_profile: ResourceProfile,
    pub integration: IntegrationConfig,
    pub desktop_integration: DesktopIntegration,
}

/// Window behavior configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowBehavior {
    pub startup_mode: StartupMode,
    pub focus_behavior: FocusBehavior,
    pub stacking_behavior: StackingBehavior,
    pub gesture_support: bool,
    pub multi_window: bool,
    pub picture_in_picture: bool,
}

impl Default for WindowBehavior {
    fn default() -> Self {
        Self {
            startup_mode: StartupMode::Normal,
            focus_behavior: FocusBehavior::ClickToFocus,
            stacking_behavior: StackingBehavior::Normal,
            gesture_support: true,
            multi_window: true,
            picture_in_picture: true,
        }
    }
}

/// Application startup mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StartupMode {
    #[default]
    Normal,
    Minimized,
    Maximized,
    Fullscreen,
    Hidden,
}

/// Focus behavior
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FocusBehavior {
    #[default]
    ClickToFocus,
    FocusFollowsMouse,
    StrictFocus,
}

/// Window stacking behavior
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StackingBehavior {
    #[default]
    Normal,
    AlwaysOnTop,
    Below,
    Dock,
}

/// Resource profile for application
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceProfile {
    pub cpu_quota: Option<f32>,       // CPU percentage (0.0-100.0)
    pub memory_limit_mb: Option<u64>, // Memory limit in MB
    pub gpu_memory_mb: Option<u64>,   // GPU memory limit
    pub io_priority: IoPriority,
    pub cpu_affinity: Option<Vec<u32>>, // CPU core affinity
    pub network_limit: Option<NetworkLimit>,
}

impl Default for ResourceProfile {
    fn default() -> Self {
        Self {
            cpu_quota: Some(80.0),
            memory_limit_mb: Some(2048),
            gpu_memory_mb: Some(1024),
            io_priority: IoPriority::Normal,
            cpu_affinity: None,
            network_limit: None,
        }
    }
}

/// I/O priority
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum IoPriority {
    Idle,
    BestEffort,
    #[default]
    Normal,
    RealTime,
}

/// Network bandwidth limit
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkLimit {
    pub upload_kbps: Option<u64>,
    pub download_kbps: Option<u64>,
}

/// Integration configuration with Mark Linux desktop
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationConfig {
    pub enable_clipboard_sync: bool,
    pub enable_notifications: bool,
    pub enable_file_sharing: bool,
    pub enable_drag_drop: bool,
    pub enable_unified_clipboard: bool,
    pub custom_protocols: Vec<String>,
}

impl Default for IntegrationConfig {
    fn default() -> Self {
        Self {
            enable_clipboard_sync: true,
            enable_notifications: true,
            enable_file_sharing: true,
            enable_drag_drop: true,
            enable_unified_clipboard: true,
            custom_protocols: Vec::new(),
        }
    }
}

/// Desktop integration settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopIntegration {
    pub show_in_launcher: bool,
    pub create_desktop_entry: bool,
    pub mime_types: Vec<String>,
    pub url_schemes: Vec<String>,
    pub shortcuts: Vec<DesktopShortcut>,
    pub category: DesktopCategory,
}

impl Default for DesktopIntegration {
    fn default() -> Self {
        Self {
            show_in_launcher: true,
            create_desktop_entry: true,
            mime_types: Vec::new(),
            url_schemes: Vec::new(),
            shortcuts: Vec::new(),
            category: DesktopCategory::Utility,
        }
    }
}

/// Desktop application category (freedesktop.org)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DesktopCategory {
    AudioVideo,
    Audio,
    Video,
    Development,
    Education,
    Game,
    Graphics,
    Network,
    Office,
    Settings,
    System,
    #[default]
    Utility,
    Other,
}

/// Desktop shortcut
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopShortcut {
    pub name: String,
    pub command: String,
    pub icon: Option<String>,
    pub terminal: bool,
}

/// Icon handling utilities
pub mod icon {
    use super::*;
    use image::{DynamicImage, ImageFormat};

    /// Load icon from file
    pub fn load_icon(path: &Path) -> Result<DynamicImage, MaiError> {
        let img = image::open(path)
            .map_err(|e| MaiError::ConfigError(format!("Failed to load icon: {}", e)))?;
        Ok(img)
    }

    /// Resize icon to target size
    pub fn resize_icon(img: DynamicImage, width: u32, height: u32) -> DynamicImage {
        img.resize_exact(width, height, image::imageops::FilterType::Lanczos3)
    }

    /// Convert to PNG bytes
    pub fn to_png_bytes(img: &DynamicImage) -> Result<Vec<u8>, MaiError> {
        let mut bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png)
            .map_err(|e| MaiError::ConfigError(format!("Failed to encode PNG: {}", e)))?;
        Ok(bytes)
    }

    /// Convert to base64 data URI
    pub fn to_data_uri(img: &DynamicImage) -> Result<String, MaiError> {
        let bytes = to_png_bytes(img)?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:image/png;base64,{}", encoded))
    }

    /// Extract icon from APK
    pub fn extract_from_apk(_apk_path: &Path, _icon_name: &str) -> Result<DynamicImage, MaiError> {
        // TODO: Implement APK icon extraction using zip crate
        Err(MaiError::ConfigError("Not implemented".to_string()))
    }

    /// Generate icon at multiple sizes
    pub fn generate_icon_set(img: DynamicImage) -> Result<HashMap<u32, Vec<u8>>, MaiError> {
        let sizes = [16, 24, 32, 48, 64, 96, 128, 256, 512];
        let mut result = HashMap::new();

        for size in sizes {
            let resized = resize_icon(img.clone(), size, size);
            let bytes = to_png_bytes(&resized)?;
            result.insert(size, bytes);
        }

        Ok(result)
    }

    /// Save icon set to directory
    pub fn save_icon_set(icons: HashMap<u32, Vec<u8>>, output_dir: &Path) -> Result<(), MaiError> {
        std::fs::create_dir_all(output_dir)
            .map_err(|e| MaiError::ConfigError(format!("Failed to create directory: {}", e)))?;

        for (size, bytes) in icons {
            let path = output_dir.join(format!("icon_{}x{}.png", size, size));
            std::fs::write(path, bytes)
                .map_err(|e| MaiError::ConfigError(format!("Failed to write icon: {}", e)))?;
        }

        Ok(())
    }
}

/// APK metadata extraction
pub mod apk {
    use super::*;

    use std::io::Read;
    use zip::ZipArchive;

    /// Extract metadata from APK
    pub fn extract_metadata(apk_path: &Path) -> Result<super::AppMetadata, MaiError> {
        let file = std::fs::File::open(apk_path)
            .map_err(|e| MaiError::ConfigError(format!("Failed to open APK: {}", e)))?;

        let mut archive = ZipArchive::new(file)
            .map_err(|e| MaiError::ConfigError(format!("Failed to read APK: {}", e)))?;

        // Read AndroidManifest.xml
        let manifest_xml = read_manifest(&mut archive)?;
        let (
            package_name,
            activity_name,
            version_name,
            version_code,
            label,
            icon_name,
            permissions,
            min_sdk,
            target_sdk,
        ) = parse_manifest(&manifest_xml)?;

        // Find icon
        let icon_data = extract_icon(&mut archive, &icon_name)?;

        // Detect native ABIs from lib/<abi>/ entries
        let abi_support = detect_native_abis(&archive);

        Ok(super::AppMetadata {
            package_name,
            activity_name,
            label: label.unwrap_or_default(),
            version_name: version_name.unwrap_or_default(),
            version_code: version_code.unwrap_or(0),
            icon_path: None,
            categories: Vec::new(),
            permissions: permissions.unwrap_or_default(),
            min_sdk_version: min_sdk.unwrap_or(0),
            target_sdk_version: target_sdk.unwrap_or(0),
            supports_native_x86_64: abi_support.supports_native_x86_64,
            supports_native_x86: abi_support.supports_native_x86,
            supports_native_arm64: abi_support.supports_native_arm64,
            supports_native_arm32: abi_support.supports_native_arm32,
            requires_arm_translation: abi_support.requires_arm_translation,
            icon_data,
            signer_sha256: None,
        })
    }

    struct NativeAbiSupport {
        supports_native_x86_64: bool,
        supports_native_x86: bool,
        supports_native_arm64: bool,
        supports_native_arm32: bool,
        requires_arm_translation: bool,
    }

    fn detect_native_abis(archive: &ZipArchive<std::fs::File>) -> NativeAbiSupport {
        let mut supports_native_x86_64 = false;
        let mut supports_native_x86 = false;
        let mut supports_native_arm64 = false;
        let mut supports_native_arm32 = false;

        for name in archive.file_names() {
            let Some(rest) = name.strip_prefix("lib/") else {
                continue;
            };
            let Some((abi, file)) = rest.split_once('/') else {
                continue;
            };
            if file.is_empty() {
                continue;
            }
            match abi {
                "x86_64" => supports_native_x86_64 = true,
                "x86" => supports_native_x86 = true,
                "arm64-v8a" => supports_native_arm64 = true,
                "armeabi-v7a" | "armeabi" => supports_native_arm32 = true,
                _ => {}
            }
        }

        let requires_arm_translation = !supports_native_x86_64
            && (supports_native_arm64 || (supports_native_arm32 && !supports_native_x86));

        NativeAbiSupport {
            supports_native_x86_64,
            supports_native_x86,
            supports_native_arm64,
            supports_native_arm32,
            requires_arm_translation,
        }
    }

    const MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;
    const MAX_ICON_BYTES: usize = 8 * 1024 * 1024;

    fn read_manifest(archive: &mut ZipArchive<std::fs::File>) -> Result<String, MaiError> {
        let manifest_file = archive
            .by_name("AndroidManifest.xml")
            .map_err(|e| MaiError::ConfigError(format!("AndroidManifest.xml not found: {}", e)))?;

        let mut content = String::new();
        manifest_file
            .take((MAX_MANIFEST_BYTES + 1) as u64)
            .read_to_string(&mut content)
            .map_err(|e| MaiError::ConfigError(format!("Failed to read manifest: {}", e)))?;
        if content.len() > MAX_MANIFEST_BYTES {
            return Err(MaiError::ConfigError(
                "AndroidManifest.xml exceeds 16 MiB safety bound".to_string(),
            ));
        }
        Ok(content)
    }

    fn parse_manifest(xml: &str) -> Result<ParsedAndroidManifest, MaiError> {
        use roxmltree::Document;

        let doc = Document::parse(xml)
            .map_err(|e| MaiError::ConfigError(format!("Failed to parse manifest XML: {}", e)))?;

        let root = doc.root_element();

        let package_name = root
            .attribute("package")
            .ok_or_else(|| MaiError::ConfigError("Package name not found".to_string()))?
            .to_string();

        let mut activity_name = String::new();
        let version_name = None;
        let version_code = None;
        let mut label = None;
        let mut icon_name = None;
        let mut permissions = Vec::new();
        let mut min_sdk = None;
        let mut target_sdk = None;

        // Parse uses-sdk
        for elem in root.descendants() {
            if elem.tag_name().name() == "uses-sdk" {
                min_sdk = elem
                    .attribute("android:minSdkVersion")
                    .and_then(|v| v.parse().ok());
                target_sdk = elem
                    .attribute("android:targetSdkVersion")
                    .and_then(|v| v.parse().ok());
            }
        }

        // Parse application
        for elem in root.descendants() {
            if elem.tag_name().name() == "application" {
                label = elem.attribute("android:label").map(|s| s.to_string());
                icon_name = elem.attribute("android:icon").map(|s| {
                    s.trim_start_matches('@')
                        .trim_start_matches("drawable/")
                        .to_string()
                });
            }

            if elem.tag_name().name() == "activity" && activity_name.is_empty() {
                activity_name = elem.attribute("android:name").unwrap_or("").to_string();
            }

            if elem.tag_name().name() == "uses-permission"
                && let Some(name) = elem.attribute("android:name")
            {
                permissions.push(name.to_string());
            }
        }

        Ok((
            package_name,
            activity_name,
            version_name,
            version_code,
            label,
            icon_name,
            Some(permissions),
            min_sdk,
            target_sdk,
        ))
    }

    fn extract_icon(
        archive: &mut ZipArchive<std::fs::File>,
        icon_name: &Option<String>,
    ) -> Result<Option<Vec<u8>>, MaiError> {
        if let Some(name) = icon_name {
            // Try various icon paths
            let paths = [
                format!("res/drawable/{}.png", name),
                format!("res/drawable-hdpi/{}.png", name),
                format!("res/drawable-mdpi/{}.png", name),
                format!("res/drawable-xhdpi/{}.png", name),
                format!("res/drawable-xxhdpi/{}.png", name),
                format!("res/drawable-xxxhdpi/{}.png", name),
                format!("res/mipmap-hdpi/{}.png", name),
                format!("res/mipmap-mdpi/{}.png", name),
                format!("res/mipmap-xhdpi/{}.png", name),
                format!("res/mipmap-xxhdpi/{}.png", name),
                format!("res/mipmap-xxxhdpi/{}.png", name),
            ];

            for path in paths {
                if let Ok(file) = archive.by_name(&path) {
                    let mut data = Vec::new();
                    file.take((MAX_ICON_BYTES + 1) as u64)
                        .read_to_end(&mut data)
                        .map_err(|e| MaiError::ConfigError(e.to_string()))?;
                    if data.len() > MAX_ICON_BYTES {
                        return Err(MaiError::ConfigError(
                            "APK icon entry exceeds 8 MiB safety bound".to_string(),
                        ));
                    }
                    return Ok(Some(data));
                }
            }
        }
        Ok(None)
    }
}

/// Application icon utilities
pub mod icon_utils {
    use super::*;
    use image::{DynamicImage, GenericImageView, ImageFormat};

    /// Resize image maintaining aspect ratio
    pub fn resize_keep_aspect(img: DynamicImage, max_width: u32, max_height: u32) -> DynamicImage {
        let (width, height) = img.dimensions();

        let scale = (max_width as f32 / width as f32).min(max_height as f32 / height as f32);

        if scale >= 1.0 {
            return img;
        }

        let new_width = (width as f32 * scale) as u32;
        let new_height = (height as f32 * scale) as u32;

        img.resize_exact(new_width, new_height, image::imageops::FilterType::Lanczos3)
    }

    /// Create icon set for different densities
    pub fn create_icon_set(img: DynamicImage) -> Result<HashMap<String, Vec<u8>>, MaiError> {
        let densities = [
            ("mdpi", 48),
            ("hdpi", 72),
            ("xhdpi", 96),
            ("xxhdpi", 144),
            ("xxxhdpi", 192),
        ];

        let mut result = HashMap::new();

        for (density, size) in densities {
            let resized = resize_keep_aspect(img.clone(), size, size);
            let mut bytes = Vec::new();
            resized
                .write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png)
                .map_err(|e| MaiError::ConfigError(e.to_string()))?;

            result.insert(density.to_string(), bytes);
        }

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::{apk, icon_utils};
    use std::io::Write;
    use tempfile::TempDir;

    fn write_test_apk(dir: &TempDir, name: &str, lib_entries: &[&str]) -> std::path::PathBuf {
        let apk_path = dir.path().join(name);
        let file = std::fs::File::create(&apk_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Stored);

        writer.start_file("AndroidManifest.xml", options).unwrap();
        writer
            .write_all(
                br#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.example.abi">
                    <uses-sdk android:minSdkVersion="24" android:targetSdkVersion="34" />
                    <application android:label="ABI Test">
                        <activity android:name="com.example.abi.MainActivity" />
                    </application>
                </manifest>"#,
            )
            .unwrap();

        for entry in lib_entries {
            writer.start_file(*entry, options).unwrap();
            writer.write_all(b"\x7fELF").unwrap();
        }
        writer.finish().unwrap();
        apk_path
    }

    #[test]
    fn icon_set_contains_five_distinct_android_densities() {
        let img = image::DynamicImage::new_rgba8(256, 256);
        let set = icon_utils::create_icon_set(img).unwrap();
        assert_eq!(set.len(), 5);
        for density in ["mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"] {
            assert!(set.contains_key(density), "missing density {density}");
        }
        let xxhdpi = image::load_from_memory(&set["xxhdpi"]).unwrap();
        assert_eq!(xxhdpi.width(), 144);
        assert_eq!(xxhdpi.height(), 144);
    }

    #[test]
    fn extract_metadata_detects_all_abi_combinations() {
        let dir = TempDir::new().unwrap();

        let arm32_v7a = apk::extract_metadata(&write_test_apk(
            &dir,
            "arm32_v7a.apk",
            &["lib/armeabi-v7a/liba.so"],
        ))
        .unwrap();
        assert!(!arm32_v7a.supports_native_x86_64);
        assert!(!arm32_v7a.supports_native_x86);
        assert!(!arm32_v7a.supports_native_arm64);
        assert!(arm32_v7a.supports_native_arm32);
        assert!(arm32_v7a.requires_arm_translation);

        let arm32_legacy = apk::extract_metadata(&write_test_apk(
            &dir,
            "arm32_legacy.apk",
            &["lib/armeabi/liba.so"],
        ))
        .unwrap();
        assert!(!arm32_legacy.supports_native_x86_64);
        assert!(!arm32_legacy.supports_native_x86);
        assert!(!arm32_legacy.supports_native_arm64);
        assert!(arm32_legacy.supports_native_arm32);
        assert!(arm32_legacy.requires_arm_translation);

        let arm64 = apk::extract_metadata(&write_test_apk(
            &dir,
            "arm64.apk",
            &["lib/arm64-v8a/liba.so"],
        ))
        .unwrap();
        assert!(!arm64.supports_native_x86_64);
        assert!(!arm64.supports_native_x86);
        assert!(arm64.supports_native_arm64);
        assert!(!arm64.supports_native_arm32);
        assert!(arm64.requires_arm_translation);

        let dual_arm = apk::extract_metadata(&write_test_apk(
            &dir,
            "dual_arm.apk",
            &["lib/arm64-v8a/liba.so", "lib/armeabi-v7a/liba.so"],
        ))
        .unwrap();
        assert!(!dual_arm.supports_native_x86_64);
        assert!(!dual_arm.supports_native_x86);
        assert!(dual_arm.supports_native_arm64);
        assert!(dual_arm.supports_native_arm32);
        assert!(dual_arm.requires_arm_translation);

        let x86 =
            apk::extract_metadata(&write_test_apk(&dir, "x86.apk", &["lib/x86/liba.so"])).unwrap();
        assert!(!x86.supports_native_x86_64);
        assert!(x86.supports_native_x86);
        assert!(!x86.supports_native_arm64);
        assert!(!x86.supports_native_arm32);
        assert!(!x86.requires_arm_translation);

        let x86_64 =
            apk::extract_metadata(&write_test_apk(&dir, "x86_64.apk", &["lib/x86_64/liba.so"]))
                .unwrap();
        assert!(x86_64.supports_native_x86_64);
        assert!(!x86_64.supports_native_x86);
        assert!(!x86_64.supports_native_arm64);
        assert!(!x86_64.supports_native_arm32);
        assert!(!x86_64.requires_arm_translation);

        let mixed = apk::extract_metadata(&write_test_apk(
            &dir,
            "mixed.apk",
            &["lib/armeabi-v7a/liba.so", "lib/x86/liba.so"],
        ))
        .unwrap();
        assert!(!mixed.supports_native_x86_64);
        assert!(mixed.supports_native_x86);
        assert!(!mixed.supports_native_arm64);
        assert!(mixed.supports_native_arm32);
        assert!(!mixed.requires_arm_translation);

        let arm64_x86 = apk::extract_metadata(&write_test_apk(
            &dir,
            "arm64_x86.apk",
            &["lib/arm64-v8a/liba.so", "lib/x86/liba.so"],
        ))
        .unwrap();
        assert!(!arm64_x86.supports_native_x86_64);
        assert!(arm64_x86.supports_native_x86);
        assert!(arm64_x86.supports_native_arm64);
        assert!(!arm64_x86.supports_native_arm32);
        assert!(arm64_x86.requires_arm_translation);

        let pure_java = apk::extract_metadata(&write_test_apk(&dir, "pure_java.apk", &[])).unwrap();
        assert!(!pure_java.supports_native_x86_64);
        assert!(!pure_java.supports_native_x86);
        assert!(!pure_java.supports_native_arm64);
        assert!(!pure_java.supports_native_arm32);
        assert!(!pure_java.requires_arm_translation);
    }
}
