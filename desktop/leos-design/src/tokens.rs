//! Design tokens derived from the original Mark Linux brand artwork.
//!
//! The original mark is a pixel-art character on a lime-green field, wearing a
//! blue shirt and green glasses. LEOS uses that lime as its primary accent and
//! the shirt blue as a secondary accent. The logo itself is never replaced.

/// Light or dark surface set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
}

/// Accent choices available in Appearance settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Lime,
    Blue,
    Teal,
    Rose,
}

impl Accent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lime => "lime",
            Self::Blue => "blue",
            Self::Teal => "teal",
            Self::Rose => "rose",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "lime" => Some(Self::Lime),
            "blue" => Some(Self::Blue),
            "teal" => Some(Self::Teal),
            "rose" => Some(Self::Rose),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lime => "Mark Lime",
            Self::Blue => "Shirt Blue",
            Self::Teal => "Glass Teal",
            Self::Rose => "Warm Rose",
        }
    }
}

/// Concrete colour values for one theme.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: &'static str,
    pub surface: &'static str,
    pub surface_alt: &'static str,
    pub surface_high: &'static str,
    pub border: &'static str,
    pub text: &'static str,
    pub text_muted: &'static str,
    pub accent: &'static str,
    pub accent_hover: &'static str,
    pub accent_text: &'static str,
    pub blue: &'static str,
    pub warm: &'static str,
    pub success: &'static str,
    pub warning: &'static str,
    pub danger: &'static str,
    pub shadow: &'static str,
}

/// Resolved palette plus its mode and accent identity.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub mode: ThemeMode,
    pub accent: Accent,
    pub colors: Palette,
}

pub const DARK: Palette = Palette {
    bg: "#0c120e",
    surface: "#141c17",
    surface_alt: "#1b2620",
    surface_high: "#233129",
    border: "#2d3d33",
    text: "#f1f7f1",
    text_muted: "#a2b5a7",
    accent: "#b7f171",
    accent_hover: "#c9ff8a",
    accent_text: "#102008",
    blue: "#6f9cf5",
    warm: "#dfad72",
    success: "#7bd88f",
    warning: "#f2c14e",
    danger: "#ff827d",
    shadow: "rgba(0, 0, 0, 0.38)",
};

pub const LIGHT: Palette = Palette {
    bg: "#f4f7f1",
    surface: "#ffffff",
    surface_alt: "#e9f0e5",
    surface_high: "#dde8d8",
    border: "#cfdccc",
    text: "#142018",
    text_muted: "#5b6c60",
    accent: "#4f8f22",
    accent_hover: "#3f7718",
    accent_text: "#ffffff",
    blue: "#2f5fb3",
    warm: "#a76525",
    success: "#2f7d3a",
    warning: "#9a6400",
    danger: "#bd3b35",
    shadow: "rgba(30, 50, 35, 0.14)",
};

/// Resolve the palette for a mode and accent.
pub fn palette(mode: ThemeMode, accent: Accent) -> ThemePalette {
    let mut colors = match mode {
        ThemeMode::Dark => DARK,
        ThemeMode::Light => LIGHT,
    };
    let (accent_color, accent_hover, accent_text) = match (mode, accent) {
        (ThemeMode::Dark, Accent::Lime) => ("#b7f171", "#c9ff8a", "#102008"),
        (ThemeMode::Dark, Accent::Blue) => ("#7aa7ff", "#9bc0ff", "#08142b"),
        (ThemeMode::Dark, Accent::Teal) => ("#62d9c4", "#8cebda", "#04201b"),
        (ThemeMode::Dark, Accent::Rose) => ("#ff9caf", "#ffbccb", "#2a0a11"),
        (ThemeMode::Light, Accent::Lime) => ("#4f8f22", "#3f7718", "#ffffff"),
        (ThemeMode::Light, Accent::Blue) => ("#2f5fb3", "#244c94", "#ffffff"),
        (ThemeMode::Light, Accent::Teal) => ("#167d6c", "#11665a", "#ffffff"),
        (ThemeMode::Light, Accent::Rose) => ("#a83e58", "#8e3048", "#ffffff"),
    };
    colors.accent = accent_color;
    colors.accent_hover = accent_hover;
    colors.accent_text = accent_text;
    ThemePalette {
        mode,
        accent,
        colors,
    }
}

/// Spacing scale, in logical pixels.
pub const SPACE_1: i32 = 4;
pub const SPACE_2: i32 = 8;
pub const SPACE_3: i32 = 12;
pub const SPACE_4: i32 = 16;
pub const SPACE_5: i32 = 24;
pub const SPACE_6: i32 = 32;
pub const SPACE_7: i32 = 48;

/// Corner radii.
pub const RADIUS_SM: i32 = 8;
pub const RADIUS_MD: i32 = 12;
pub const RADIUS_LG: i32 = 18;
pub const RADIUS_XL: i32 = 26;

/// Type scale.
pub const FONT_FAMILY: &str = "Inter, Noto Sans, Cantarell, sans-serif";
pub const FONT_MONO: &str = "JetBrains Mono, Noto Sans Mono, monospace";
pub const FONT_H1: i32 = 30;
pub const FONT_H2: i32 = 22;
pub const FONT_H3: i32 = 17;
pub const FONT_BODY: i32 = 14;
pub const FONT_SMALL: i32 = 12;

/// Convert `#rrggbb` to a GTK CSS `rgba()` string with the requested alpha.
pub fn rgba(hex: &str, alpha: f32) -> String {
    let value = hex.trim_start_matches('#');
    let (r, g, b) = if value.len() >= 6 {
        (
            u8::from_str_radix(&value[0..2], 16).unwrap_or(0),
            u8::from_str_radix(&value[2..4], 16).unwrap_or(0),
            u8::from_str_radix(&value[4..6], 16).unwrap_or(0),
        )
    } else {
        (0, 0, 0)
    };
    format!("rgba({r}, {g}, {b}, {alpha:.2})")
}
