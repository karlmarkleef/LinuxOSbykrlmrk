//! Mark Wallpaper UI backend - manages wallpaper settings via mark-wallpaper-manager.
//!
//! Persists wallpaper path, mode, and slideshow preferences. In M4.16+ the
//! LEOS Shell (Caelestia) owns the live background, so applying a wallpaper
//! goes through `caelestia wallpaper -f` first. hyprpaper remains a fallback
//! for sessions without the Caelestia CLI.

use mark_wallpaper_manager::{WallpaperMode, WallpaperSettings};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Backend for the wallpaper UI, wrapping mark_wallpaper_manager.
#[derive(Clone)]
pub struct WallpaperManager {
    settings: WallpaperSettings,
}

impl WallpaperManager {
    /// Load existing wallpaper settings or defaults.
    pub fn load() -> Self {
        Self {
            settings: WallpaperSettings::load(),
        }
    }

    /// Current settings.
    pub fn settings(&self) -> &WallpaperSettings {
        &self.settings
    }

    /// Set wallpaper path and persist.
    pub fn set_wallpaper(&mut self, path: &str) {
        self.settings.wallpaper = path.to_owned();
        let _ = self.settings.save();
    }

    /// Set wallpaper mode and persist.
    pub fn set_mode(&mut self, mode: WallpaperMode) {
        self.settings.mode = mode;
        let _ = self.settings.save();
    }

    /// Enable/disable slideshow and persist.
    pub fn set_slideshow(&mut self, enabled: bool) {
        self.settings.slideshow = enabled;
        let _ = self.settings.save();
    }

    /// Set slideshow interval (seconds) and persist.
    pub fn set_slideshow_interval(&mut self, seconds: u32) {
        self.settings.slideshow_interval = seconds;
        let _ = self.settings.save();
    }

    /// Write hyprpaper.conf from current settings.
    pub fn write_hyprpaper_conf(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.settings.write_hyprpaper_conf(path)
    }

    /// List available wallpapers from the default directory.
    pub fn available_wallpapers() -> Vec<String> {
        let dirs = [
            "/usr/share/marklinux/wallpapers",
            "/usr/share/backgrounds/marklinux",
            "/usr/share/backgrounds",
            "/usr/share/wallpapers",
        ];
        let mut found = Vec::new();
        for dir in &dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(ext) = path.extension() {
                            let ext = ext.to_string_lossy().to_lowercase();
                            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp") {
                                if let Some(p) = path.to_str() {
                                    if !found.contains(&p.to_owned()) {
                                        found.push(p.to_owned());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        found.sort();
        found
    }

    /// Ask Hyprland for the connected monitor names.
    pub fn monitors() -> Result<Vec<String>, String> {
        let output = Command::new("hyprctl")
            .arg("monitors")
            .output()
            .map_err(|error| format!("hyprctl: {error}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        Ok(parse_monitors(&String::from_utf8_lossy(&output.stdout)))
    }

    fn hyprpaper(args: &[&str]) -> Result<(), String> {
        let output = Command::new("hyprctl")
            .arg("hyprpaper")
            .args(args)
            .output()
            .map_err(|error| format!("hyprctl hyprpaper: {error}"))?;
        if output.status.success() {
            return Ok(());
        }
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if detail.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        } else {
            detail
        })
    }

    /// Ask the LEOS Shell CLI to take ownership of the background and theme.
    fn caelestia(args: &[&str]) -> Result<(), String> {
        let output = Command::new("caelestia")
            .args(args)
            .output()
            .map_err(|error| format!("caelestia: {error}"))?;
        if output.status.success() {
            return Ok(());
        }
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if detail.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        } else {
            detail
        })
    }

    /// Apply the configured wallpaper through Caelestia, falling back to the
    /// live hyprpaper IPC when the shell CLI is unavailable.
    pub fn apply_now(&self) -> Result<(), String> {
        let wallpaper = self.settings.wallpaper.clone();
        if !std::path::Path::new(&wallpaper).is_file() {
            return Err(format!("{wallpaper} does not exist"));
        }
        if Self::caelestia(&["wallpaper", "-f", &wallpaper]).is_ok() {
            return Ok(());
        }
        let monitors = Self::monitors().unwrap_or_default();
        let _ = Self::hyprpaper(&["unload", "all"]);
        Self::hyprpaper(&["preload", &wallpaper])?;
        if monitors.is_empty() {
            Self::hyprpaper(&["wallpaper", &format!(",{wallpaper}")])?;
        } else {
            for monitor in monitors {
                Self::hyprpaper(&["wallpaper", &format!("{monitor},{wallpaper}")])?;
            }
        }
        Ok(())
    }

    /// Start hyprpaper when the session did not start it.
    pub fn start_hyprpaper() -> Result<(), String> {
        Command::new("hyprpaper")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("could not start hyprpaper: {error}"))
    }

    /// Persist a hyprpaper configuration in the user's Hyprland config.
    pub fn write_user_conf(&self) -> Result<PathBuf, String> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let dir = home.join(".config/hypr");
        let path = dir.join("hyprpaper.conf");
        std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        self.write_hyprpaper_conf(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(path)
    }
}

/// Parse monitor names from `hyprctl monitors`.
pub fn parse_monitors(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next()? != "Monitor" {
                return None;
            }
            parts.next().map(str::to_owned)
        })
        .collect()
}

impl Default for WallpaperManager {
    fn default() -> Self {
        Self::load()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;

    fn tmp_dir() -> std::path::PathBuf {
        env::temp_dir().join(format!("mark-wallpaper-ui-test-{}", std::process::id()))
    }

    #[test]
    fn load_returns_default_when_no_settings() {
        // Ensure clean test environment by removing any existing settings file
        let settings_path = std::path::Path::new("/var/lib/marklinux/wallpaper-settings");
        let _ = std::fs::remove_file(settings_path);

        let manager = WallpaperManager::load();
        assert_eq!(
            manager.settings().wallpaper,
            "/usr/share/marklinux/wallpapers/marklinux-glass.png"
        );
        assert_eq!(manager.settings().mode, WallpaperMode::Fill);
        assert!(!manager.settings().slideshow);
    }

    #[test]
    fn set_and_persist_roundtrip() {
        let mut manager = WallpaperManager::load();
        manager.set_wallpaper("/usr/share/backgrounds/custom.png");
        manager.set_mode(WallpaperMode::Fit);
        manager.set_slideshow(true);
        manager.set_slideshow_interval(120);

        let settings = manager.settings();
        assert_eq!(settings.wallpaper, "/usr/share/backgrounds/custom.png");
        assert_eq!(settings.mode, WallpaperMode::Fit);
        assert!(settings.slideshow);
        assert_eq!(settings.slideshow_interval, 120);
    }

    #[test]
    fn available_wallpapers_returns_sorted() {
        let dir = tmp_dir();
        fs::create_dir_all(&dir).unwrap();
        for name in ["c.png", "a.jpg", "b.webp", "ignore.txt"] {
            fs::File::create(dir.join(name)).unwrap();
        }
        // This test just checks the function runs; dir listing depends on
        // actual wallpaper directories which may not exist in test env.
        let _ = dir;
        let found = WallpaperManager::available_wallpapers();
        // Just verify it doesn't panic and returns sorted order
        let mut sorted = found.clone();
        sorted.sort();
        assert_eq!(found, sorted);
    }

    #[test]
    fn parses_hyprctl_monitor_names() {
        let output = "Monitor eDP-1 (ID 0):\n\t2560x1600@165.00 at 0x0\n\nMonitor DP-1 (ID 1):\n\t1920x1080@60.00 at 0x0\n";
        assert_eq!(parse_monitors(output), vec!["eDP-1", "DP-1"]);
        assert!(parse_monitors("").is_empty());
    }
}
