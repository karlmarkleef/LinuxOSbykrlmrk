//! Input device configuration backend for Mark Linux.
//!
//! Reads and writes Hyprland input configuration and libinput settings.
//! No GTK4 dependency; pure std library so this crate compiles and tests in
//! any Rust toolchain environment.

use std::fs;
use std::io;
use std::path::Path;

/// Mouse settings as reported by Hyprland input config.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseSettings {
    pub natural_scroll: bool,
    pub sensitivity: f64, // 0.0 .. 1.0 (Hyprland input.sensitivity)
    pub touchpad: bool,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            natural_scroll: false,
            sensitivity: 0.0,
            touchpad: false,
        }
    }
}

/// Keyboard settings as reported by Hyprland input config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardSettings {
    pub kb_layout: String,
    pub kb_variant: Option<String>,
    pub kb_rules: Option<String>,
    pub kb_model: Option<String>,
    pub kb_options: Option<String>,
}

/// All input settings parsed from Hyprland config.
#[derive(Debug, Clone, PartialEq)]
pub struct InputSettings {
    pub mouse: MouseSettings,
    pub keyboard: KeyboardSettings,
}

impl Default for KeyboardSettings {
    fn default() -> Self {
        Self {
            kb_layout: "us".to_owned(),
            kb_variant: None,
            kb_rules: None,
            kb_model: None,
            kb_options: None,
        }
    }
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            mouse: MouseSettings::default(),
            keyboard: KeyboardSettings::default(),
        }
    }
}

/// Parse Hyprland input section from config text.
pub fn parse_hyprland_input(text: &str) -> InputSettings {
    let mut mouse = MouseSettings::default();
    let mut keyboard = KeyboardSettings::default();

    // Track brace depth so nested blocks (e.g. `touchpad = {`) don't
    // prematurely close the outer `input = {` block.
    let mut brace_depth: u32 = 0;
    let mut in_input_block = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed == "touchpad = {" {
            mouse.touchpad = true;
            brace_depth += 1;
            continue;
        }
        if trimmed.ends_with('{') {
            brace_depth += 1;
            if trimmed == "input = {" {
                in_input_block = true;
            }
            continue;
        }
        if trimmed == "}" {
            if brace_depth > 0 {
                brace_depth -= 1;
            }
            if brace_depth == 0 {
                in_input_block = false;
            }
            continue;
        }
        if !in_input_block {
            continue;
        }

        // Inside the input block, parse key = value lines.
        if let Some(rest) = trimmed.strip_prefix("natural_scroll = ") {
            mouse.natural_scroll = rest.trim() == "true";
        }
        if let Some(rest) = trimmed.strip_prefix("sensitivity = ") {
            mouse.sensitivity = rest.trim().parse::<f64>().unwrap_or(0.0);
        }
        if let Some(rest) = trimmed.strip_prefix("kb_layout = ") {
            keyboard.kb_layout = rest.trim().trim_matches('"').to_owned();
        }
        if let Some(rest) = trimmed.strip_prefix("kb_variant = ") {
            keyboard.kb_variant = Some(rest.trim().trim_matches('"').to_owned());
        }
        if let Some(rest) = trimmed.strip_prefix("kb_rules = ") {
            keyboard.kb_rules = Some(rest.trim().trim_matches('"').to_owned());
        }
        if let Some(rest) = trimmed.strip_prefix("kb_model = ") {
            keyboard.kb_model = Some(rest.trim().trim_matches('"').to_owned());
        }
        if let Some(rest) = trimmed.strip_prefix("kb_options = ") {
            keyboard.kb_options = Some(rest.trim().trim_matches('"').to_owned());
        }
        if trimmed == "touchpad = {" {
            mouse.touchpad = true;
        }
    }

    InputSettings { mouse, keyboard }
}

/// Read Hyprland input config from a file path.
pub fn read_hyprland_input(path: &Path) -> io::Result<InputSettings> {
    let text = fs::read_to_string(path)?;
    Ok(parse_hyprland_input(&text))
}

/// Serialize input settings to Hyprland config text fragment.
pub fn serialize_hyprland_input(settings: &InputSettings) -> String {
    let mut out = String::new();
    out.push_str("input = {\n");
    out.push_str(&format!(
        "    touchpad = {{\n        natural_scroll = {}\n        sensitivity = {:.2}\n    }}\n",
        if settings.mouse.natural_scroll {
            "true"
        } else {
            "false"
        },
        settings.mouse.sensitivity
    ));
    out.push_str(&format!(
        "    kb_layout = {}\n",
        settings.keyboard.kb_layout
    ));
    if let Some(v) = &settings.keyboard.kb_variant {
        out.push_str(&format!("    kb_variant = {v}\n"));
    }
    if let Some(r) = &settings.keyboard.kb_rules {
        out.push_str(&format!("    kb_rules = {r}\n"));
    }
    if let Some(m) = &settings.keyboard.kb_model {
        out.push_str(&format!("    kb_model = {m}\n"));
    }
    if let Some(o) = &settings.keyboard.kb_options {
        out.push_str(&format!("    kb_options = {o}\n"));
    }
    out.push_str("}\n");
    out
}

/// Persist input settings to a Hyprland config file atomically.
pub fn write_hyprland_input(path: &Path, settings: &InputSettings) -> io::Result<()> {
    let text = serialize_hyprland_input(settings);
    mark_system_backend::atomic_write(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hyprland_input_block() {
        let text = "input = {\n    touchpad = {\n        natural_scroll = false\n        sensitivity = 0\n    }\n    kb_layout = us\n    kb_variant = \"\"\n}\n";
        let settings = parse_hyprland_input(text);
        assert!(!settings.mouse.natural_scroll);
        assert_eq!(settings.mouse.sensitivity, 0.0);
        assert!(settings.mouse.touchpad);
        assert_eq!(settings.keyboard.kb_layout, "us");
        assert_eq!(settings.keyboard.kb_variant, Some("".to_owned()));
    }

    #[test]
    fn serializes_and_parses_roundtrip() {
        let settings = InputSettings {
            mouse: MouseSettings {
                natural_scroll: true,
                sensitivity: 0.5,
                touchpad: true,
            },
            keyboard: KeyboardSettings {
                kb_layout: "de".to_owned(),
                kb_variant: Some("nodeadkeys".to_owned()),
                kb_rules: Some("evdev".to_owned()),
                kb_model: Some("pc105".to_owned()),
                kb_options: Some("caps:escape".to_owned()),
            },
        };
        let text = serialize_hyprland_input(&settings);
        let parsed = parse_hyprland_input(&text);
        assert_eq!(parsed, settings);
    }

    #[test]
    fn default_input_settings_are_valid() {
        let settings = InputSettings::default();
        assert!(!settings.mouse.natural_scroll);
        assert_eq!(settings.mouse.sensitivity, 0.0);
        assert_eq!(settings.keyboard.kb_layout, "us");
    }
}
