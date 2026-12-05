//! LEOS design system for Mark Linux.
//!
//! A single source of truth for colour, typography, spacing, radii, and the
//! reusable GTK4 presentation components shared by the desktop applications.
//! System operations deliberately do not live in this crate.

pub mod integration;
pub mod theme;
pub mod tokens;
pub mod widgets;

pub use theme::{apply, current, load, save, Accent, Theme, ThemeMode};
pub use tokens::{palette, Palette, ThemePalette};

/// CSS class applied to every top-level LEOS window.
pub const WINDOW_CLASS: &str = "leos-window";

/// CSS class applied to the root container of a LEOS page.
pub const ROOT_CLASS: &str = "leos-root";
