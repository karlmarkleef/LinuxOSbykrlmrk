//! Screenshot configuration, output formats, and recent-file history.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Maximum number of recent screenshots retained in the configuration.
pub const MAX_RECENT: usize = 12;

/// Image format written by the screenshot editor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl OutputFormat {
    /// File extension without the leading dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    /// Human-readable format name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
        }
    }

    /// MIME type for clipboard and file-manager metadata.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }

    /// Resolve a format from a file extension (case-insensitive).
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            _ => None,
        }
    }

    /// Resolve a format from a path's extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|extension| extension.to_str())
            .and_then(Self::from_extension)
    }

    /// All formats in menu order.
    pub fn all() -> [Self; 3] {
        [Self::Png, Self::Jpeg, Self::Webp]
    }
}

/// Persisted screenshot preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenshotConfig {
    /// Directory that receives quick-saved screenshots.
    pub save_directory: PathBuf,
    /// `chrono` strftime pattern used for generated filenames.
    pub filename_pattern: String,
    /// Format used by quick save and as the Save As default.
    pub default_format: OutputFormat,
    /// Countdown in seconds before a capture starts.
    pub capture_delay: u32,
    /// Include the mouse cursor in captures.
    pub show_cursor: bool,
    /// Copy every capture to the Wayland clipboard.
    pub auto_copy_clipboard: bool,
    /// Send a desktop notification after capture and save.
    pub notifications: bool,
    /// JPEG encoder quality (1-100).
    pub jpeg_quality: u8,
    /// WebP encoder quality (1-100). The bundled encoder is lossless.
    pub webp_quality: u8,
    /// Most recent screenshot paths, newest first.
    pub recent: Vec<PathBuf>,
    /// Last selected monitor name.
    pub monitor: Option<String>,
}

impl Default for ScreenshotConfig {
    fn default() -> Self {
        let pictures = dirs::picture_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Pictures")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        Self {
            save_directory: pictures.join("Screenshots"),
            filename_pattern: "Screenshot_%Y-%m-%d_%H-%M-%S".to_string(),
            default_format: OutputFormat::Png,
            capture_delay: 0,
            show_cursor: false,
            auto_copy_clipboard: true,
            notifications: true,
            jpeg_quality: 92,
            webp_quality: 92,
            recent: Vec::new(),
            monitor: None,
        }
    }
}

impl ScreenshotConfig {
    /// Configuration file path: `~/.config/leos/screenshot/config.toml`.
    pub fn config_path() -> PathBuf {
        dirs::config_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("leos")
            .join("screenshot")
            .join("config.toml")
    }

    /// Load the configuration, falling back to defaults on any error.
    pub fn load() -> Self {
        let path = Self::config_path();
        std::fs::read_to_string(path)
            .ok()
            .and_then(|contents| toml::from_str(&contents).ok())
            .unwrap_or_default()
    }

    /// Persist the configuration atomically.
    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let contents = toml::to_string_pretty(self)?;
        let temporary = path.with_extension("toml.tmp");
        std::fs::write(&temporary, contents)?;
        std::fs::rename(temporary, path)?;
        Ok(())
    }

    /// Encoder quality for the requested format.
    pub fn quality(&self, format: OutputFormat) -> u8 {
        match format {
            OutputFormat::Png => 100,
            OutputFormat::Jpeg => self.jpeg_quality.clamp(1, 100),
            OutputFormat::Webp => self.webp_quality.clamp(1, 100),
        }
    }

    /// Create the save directory if it does not exist.
    pub fn ensure_save_directory(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.save_directory)?;
        Ok(())
    }

    /// Generate a filename using the configured pattern and format extension.
    pub fn generate_filename(&self, format: OutputFormat) -> String {
        let pattern = if self.filename_pattern.trim().is_empty() {
            "Screenshot_%Y-%m-%d_%H-%M-%S"
        } else {
            self.filename_pattern.as_str()
        };
        let stem = chrono::Local::now().format(pattern).to_string();
        format!("{}.{}", stem, format.extension())
    }

    /// Generate a filename that does not collide with an existing file.
    pub fn unique_path(&self, format: OutputFormat) -> PathBuf {
        let base = self.generate_filename(format);
        let mut candidate = self.save_directory.join(&base);
        if !candidate.exists() {
            return candidate;
        }
        let stem = base
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(base.as_str());
        for index in 1..=9999 {
            candidate =
                self.save_directory
                    .join(format!("{}_{}.{}", stem, index, format.extension()));
            if !candidate.exists() {
                return candidate;
            }
        }
        candidate
    }

    /// Record a saved screenshot at the front of the recent list.
    pub fn add_recent(&mut self, path: PathBuf) {
        self.recent.retain(|existing| existing != &path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }

    /// Recent entries that still exist on disk.
    pub fn existing_recent(&self) -> Vec<PathBuf> {
        self.recent
            .iter()
            .filter(|path| path.is_file())
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_extensions_round_trip() {
        for format in OutputFormat::all() {
            assert_eq!(
                OutputFormat::from_extension(format.extension()),
                Some(format)
            );
        }
        assert_eq!(
            OutputFormat::from_extension(".JPEG"),
            Some(OutputFormat::Jpeg)
        );
        assert_eq!(OutputFormat::from_extension("bmp"), None);
    }

    #[test]
    fn default_save_directory_is_screenshots() {
        let config = ScreenshotConfig::default();
        assert!(config.save_directory.ends_with("Screenshots"));
    }

    #[test]
    fn generated_filename_has_pattern_and_extension() {
        let config = ScreenshotConfig::default();
        let name = config.generate_filename(OutputFormat::Webp);
        assert!(name.starts_with("Screenshot_"));
        assert!(name.ends_with(".webp"));
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let directory = tempfile::tempdir().expect("tempdir");
        let config = ScreenshotConfig {
            save_directory: directory.path().to_path_buf(),
            filename_pattern: "fixed-name".to_string(),
            ..Default::default()
        };

        let first = config.unique_path(OutputFormat::Png);
        assert_eq!(
            first.file_name().and_then(|n| n.to_str()),
            Some("fixed-name.png")
        );
        std::fs::write(&first, b"one").expect("write first");

        let second = config.unique_path(OutputFormat::Png);
        assert_eq!(
            second.file_name().and_then(|n| n.to_str()),
            Some("fixed-name_1.png")
        );
    }

    #[test]
    fn recent_list_deduplicates_and_truncates() {
        let mut config = ScreenshotConfig::default();
        for index in 0..(MAX_RECENT + 4) {
            config.add_recent(PathBuf::from(format!("/tmp/{}.png", index)));
        }
        assert_eq!(config.recent.len(), MAX_RECENT);
        let newest = PathBuf::from(format!("/tmp/{}.png", MAX_RECENT + 3));
        assert_eq!(config.recent.first(), Some(&newest));

        config.add_recent(newest.clone());
        assert_eq!(config.recent.first(), Some(&newest));
        assert_eq!(
            config.recent.iter().filter(|path| **path == newest).count(),
            1
        );
    }

    #[test]
    fn config_round_trips_through_toml() {
        let mut config = ScreenshotConfig {
            default_format: OutputFormat::Jpeg,
            capture_delay: 3,
            ..Default::default()
        };
        config.add_recent(PathBuf::from("/tmp/shot.png"));
        let encoded = toml::to_string_pretty(&config).expect("encode");
        let decoded: ScreenshotConfig = toml::from_str(&encoded).expect("decode");
        assert_eq!(decoded.default_format, OutputFormat::Jpeg);
        assert_eq!(decoded.capture_delay, 3);
        assert_eq!(decoded.recent, config.recent);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let decoded: ScreenshotConfig = toml::from_str("capture_delay = 5\n").expect("decode");
        assert_eq!(decoded.capture_delay, 5);
        assert_eq!(decoded.default_format, OutputFormat::Png);
        assert!(decoded.auto_copy_clipboard);
    }
}
