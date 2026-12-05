//! Mark Linux Installer — native GTK4 frontend for the real installation engine.
//!
//! Presentation lives in `main.rs`; disk discovery, validation, and process
//! streaming live in `config.rs` and `backend.rs`.

pub mod backend;
pub mod config;

pub use config::{DiskInfo, InstallRequest};

/// Application ID for the installer.
pub const APP_ID: &str = "com.marklinux.installer";

/// Application name.
pub const APP_NAME: &str = "Mark Linux Installer";
