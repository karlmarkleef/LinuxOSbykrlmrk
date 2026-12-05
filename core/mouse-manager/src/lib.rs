//! Mouse settings persistence backend for Mark Linux.
//!
//! Persists pointer speed, primary button, scroll speed, scroll direction,
//! double-click speed, pointer size, pointer theme, and mouse acceleration
//! preferences as a key=value store under /var/lib/marklinux/mouse-settings.
//! No GTK4 dependency; pure std library.

use std::fs;
use std::io;
use std::path::Path;

/// Mouse settings persisted by Mark Linux.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseSettings {
    pub primary_button: PrimaryButton,
    pub pointer_speed: f64, // 0.0 .. 2.0
    pub scroll_speed: u32,  // 1 .. 100
    pub scroll_direction: ScrollDirection,
    pub double_click_speed: u32, // milliseconds
    pub pointer_size: u32,       // pixels
    pub pointer_theme: String,
    pub mouse_acceleration: bool,
}

/// Primary mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryButton {
    Left,
    Right,
}

impl Default for PrimaryButton {
    fn default() -> Self {
        Self::Left
    }
}

/// Scroll direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDirection {
    Natural,
    Traditional,
}

impl Default for ScrollDirection {
    fn default() -> Self {
        Self::Natural
    }
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            primary_button: PrimaryButton::Left,
            pointer_speed: 1.0,
            scroll_speed: 10,
            scroll_direction: ScrollDirection::Natural,
            double_click_speed: 500,
            pointer_size: 24,
            pointer_theme: "Adwaita".to_owned(),
            mouse_acceleration: true,
        }
    }
}

/// Default persistence path.
pub const MOUSE_SETTINGS_PATH: &str = "/var/lib/marklinux/mouse-settings";

impl MouseSettings {
    /// Read persisted mouse settings, falling back to defaults.
    pub fn load() -> MouseSettings {
        Self::load_at(Path::new(MOUSE_SETTINGS_PATH))
    }

    /// Read persisted mouse settings from an explicit file path.
    pub fn load_at(path: &Path) -> MouseSettings {
        let text = fs::read_to_string(path).unwrap_or_default();
        Self::from_conf_text(&text)
    }

    /// Persist mouse settings to the default settings path.
    pub fn save(&self) -> io::Result<()> {
        Self::save_at(Path::new(MOUSE_SETTINGS_PATH), self)
    }

    /// Persist mouse settings to an explicit file path.
    pub fn save_at(path: &Path, settings: &MouseSettings) -> io::Result<()> {
        mark_system_backend::atomic_write(path, settings.to_conf_text().as_bytes())
    }

    /// Parse mouse settings from a key=value document.
    pub fn from_conf_text(text: &str) -> MouseSettings {
        let mut settings = MouseSettings::default();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "primary-button" => {
                    settings.primary_button = if value.eq_ignore_ascii_case("right") {
                        PrimaryButton::Right
                    } else {
                        PrimaryButton::Left
                    };
                }
                "pointer-speed" => {
                    if let Ok(v) = value.parse::<f64>() {
                        settings.pointer_speed = v.clamp(0.0, 2.0);
                    }
                }
                "scroll-speed" => {
                    if let Ok(v) = value.parse::<u32>() {
                        settings.scroll_speed = v.clamp(1, 100);
                    }
                }
                "scroll-direction" => {
                    settings.scroll_direction = if value.eq_ignore_ascii_case("traditional") {
                        ScrollDirection::Traditional
                    } else {
                        ScrollDirection::Natural
                    };
                }
                "double-click-speed" => {
                    if let Ok(v) = value.parse::<u32>() {
                        settings.double_click_speed = v;
                    }
                }
                "pointer-size" => {
                    if let Ok(v) = value.parse::<u32>() {
                        settings.pointer_size = v;
                    }
                }
                "pointer-theme" => {
                    settings.pointer_theme = value.to_owned();
                }
                "mouse-acceleration" => {
                    settings.mouse_acceleration = value.eq_ignore_ascii_case("true")
                        || value.eq_ignore_ascii_case("yes")
                        || value.eq_ignore_ascii_case("1")
                        || value.eq_ignore_ascii_case("on");
                }
                _ => {}
            }
        }
        settings
    }

    /// Serialize mouse settings to key=value text.
    pub fn to_conf_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "primary-button={}\n",
            if self.primary_button == PrimaryButton::Right {
                "right"
            } else {
                "left"
            }
        ));
        out.push_str(&format!("pointer-speed={}\n", self.pointer_speed));
        out.push_str(&format!("scroll-speed={}\n", self.scroll_speed));
        out.push_str(&format!(
            "scroll-direction={}\n",
            if self.scroll_direction == ScrollDirection::Traditional {
                "traditional"
            } else {
                "natural"
            }
        ));
        out.push_str(&format!("double-click-speed={}\n", self.double_click_speed));
        out.push_str(&format!("pointer-size={}\n", self.pointer_size));
        out.push_str(&format!("pointer-theme={}\n", self.pointer_theme));
        out.push_str(&format!("mouse-acceleration={}\n", self.mouse_acceleration));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mouse_settings_are_valid() {
        let settings = MouseSettings::default();
        assert_eq!(settings.primary_button, PrimaryButton::Left);
        assert_eq!(settings.pointer_speed, 1.0);
        assert_eq!(settings.scroll_speed, 10);
        assert_eq!(settings.scroll_direction, ScrollDirection::Natural);
        assert_eq!(settings.double_click_speed, 500);
        assert_eq!(settings.pointer_size, 24);
        assert_eq!(settings.pointer_theme, "Adwaita");
        assert!(settings.mouse_acceleration);
    }

    #[test]
    fn parses_mouse_settings() {
        let settings = MouseSettings::from_conf_text(
            "primary-button=right\n\
             pointer-speed=1.5\n\
             scroll-speed=20\n\
             scroll-direction=traditional\n\
             double-click-speed=400\n\
             pointer-size=32\n\
             pointer-theme=DMZ-White\n\
             mouse-acceleration=false\n",
        );
        assert_eq!(settings.primary_button, PrimaryButton::Right);
        assert_eq!(settings.pointer_speed, 1.5);
        assert_eq!(settings.scroll_speed, 20);
        assert_eq!(settings.scroll_direction, ScrollDirection::Traditional);
        assert_eq!(settings.double_click_speed, 400);
        assert_eq!(settings.pointer_size, 32);
        assert_eq!(settings.pointer_theme, "DMZ-White");
        assert!(!settings.mouse_acceleration);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let settings =
            MouseSettings::from_conf_text("unknown-key=whatever\npointer-speed=not-a-number\n");
        assert_eq!(settings.pointer_speed, 1.0);
    }

    #[test]
    fn saves_and_loads_roundtrip() {
        let settings = MouseSettings {
            primary_button: PrimaryButton::Right,
            ..MouseSettings::default()
        };
        let temp = std::env::temp_dir().join(format!(
            "mark-mouse-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        fs::create_dir_all(&temp).unwrap();
        let path = temp.join("mouse-settings");
        MouseSettings::save_at(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("primary-button=right"));
        let loaded = MouseSettings::load_at(&path);
        assert_eq!(loaded, settings);
    }
}
