//! Application metadata and icon handling

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use base64;
use image::{DynamicImage, ImageFormat};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::{AppId, AppMetadata, MaiError, MaiResult};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupMode {
    Normal,
    Minimized,
    Maximized,
    Fullscreen,
    Hidden,
}

impl Default for StartupMode {
    fn default() -> Self {
        StartupMode::Normal
    }
}

/// Focus behavior
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FocusBehavior {
    ClickToFocus,
    FocusFollowsMouse,
    StrictFocus,
}

impl Default for FocusBehavior {
    fn default() -> Self {
        FocusBehavior::ClickToFocus
    }
}

/// Window stacking behavior
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StackingBehavior {
    Normal,
    AlwaysOnTop,
    Below,
    Dock,
}

impl Default for StackingBehavior {
    fn default() -> Self {
        StackingBehavior::Normal
    }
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IoPriority {
    Idle,
    BestEffort,
    Normal,
    RealTime,
}

impl Default for IoPriority {
    fn default() -> Self {
        IoPriority::Normal
    }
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    Utility,
    Other,
}

impl Default for DesktopCategory {
    fn default() -> Self {
        DesktopCategory::Utility
    }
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
        let encoded = base64::encode(&bytes);
        Ok(format!("data:image/png;base64,{}", encoded))
    }

    /// Extract icon from APK
    pub fn extract_from_apk(apk_path: &Path, icon_name: &str) -> Result<DynamicImage, MaiError> {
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
    use std::collections::HashMap;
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
            supports_native_x86_64: false,
            supports_native_arm64: false,
            requires_arm_translation: false,
            icon_data,
        })
    }

    fn read_manifest(archive: &mut ZipArchive<std::fs::File>) -> Result<String, MaiError> {
        let mut manifest_file = archive
            .by_name("AndroidManifest.xml")
            .map_err(|e| MaiError::ConfigError(format!("AndroidManifest.xml not found: {}", e)))?;

        let mut content = String::new();
        manifest_file
            .read_to_string(&mut content)
            .map_err(|e| MaiError::ConfigError(format!("Failed to read manifest: {}", e)))?;
        Ok(content)
    }

    fn parse_manifest(
        xml: &str,
    ) -> Result<
        (
            String,
            String,
            Option<String>,
            Option<i32>,
            Option<String>,
            Option<String>,
            Option<Vec<String>>,
            Option<i32>,
            Option<i32>,
        ),
        MaiError,
    > {
        use roxmltree::Document;

        let doc = Document::parse(xml)
            .map_err(|e| MaiError::ConfigError(format!("Failed to parse manifest XML: {}", e)))?;

        let root = doc.root_element();

        let package_name = root
            .attribute("package")
            .ok_or_else(|| MaiError::ConfigError("Package name not found".to_string()))?
            .to_string();

        let mut activity_name = String::new();
        let mut version_name = None;
        let mut version_code = None;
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
                label = elem
                    .attribute("android:label")
                    .or_else(|| elem.attribute("android:label"))
                    .map(|s| s.to_string());
                icon_name = elem.attribute("android:icon").map(|s| {
                    s.trim_start_matches('@')
                        .trim_start_matches("drawable/")
                        .to_string()
                });
            }

            if elem.tag_name().name() == "activity" {
                if activity_name.is_empty() {
                    activity_name = elem.attribute("android:name").unwrap_or("").to_string();
                }
            }

            if elem.tag_name().name() == "uses-permission" {
                if let Some(name) = elem.attribute("android:name") {
                    permissions.push(name.to_string());
                }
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
                if let Ok(mut file) = archive.by_name(&path) {
                    let mut data = Vec::new();
                    file.read_to_end(&mut data)
                        .map_err(|e| MaiError::ConfigError(e.to_string()))?;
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
            ("xxhdpi", 192),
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
