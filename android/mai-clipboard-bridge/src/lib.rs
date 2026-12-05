//! MAI Clipboard Bridge - Shared clipboard between Android and Mark Linux
//!
//! This crate provides clipboard synchronization between Android applications
// running in Waydroid and the Mark Linux Wayland desktop environment.

pub mod android_clipboard;
pub mod sync;
pub mod wayland_clipboard;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

/// Result type for clipboard bridge operations
pub type ClipboardBridgeResult<T> = Result<T, ClipboardBridgeError>;

/// Clipboard Bridge specific errors
#[derive(Error, Debug)]
pub enum ClipboardBridgeError {
    #[error("Wayland clipboard not available")]
    WaylandClipboardUnavailable,

    #[error("Android clipboard not available")]
    AndroidClipboardUnavailable,

    #[error("Clipboard format not supported: {0}")]
    FormatNotSupported(String),

    #[error("Data too large: {size} bytes (max: {max})")]
    DataTooLarge { size: usize, max: usize },

    #[error("Encoding error: {0}")]
    EncodingError(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Timeout: {0}")]
    Timeout(String),

    #[error("Internal error: {0}")]
    Internal(String),
}

/// Clipboard data formats
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum ClipboardFormat {
    Text,
    Html,
    Image,
    UriList,
    Custom(String),
}

impl std::fmt::Display for ClipboardFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClipboardFormat::Text => write!(f, "text/plain"),
            ClipboardFormat::Html => write!(f, "text/html"),
            ClipboardFormat::Image => write!(f, "image/png"),
            ClipboardFormat::UriList => write!(f, "text/uri-list"),
            ClipboardFormat::Custom(s) => write!(f, "{}", s),
        }
    }
}

/// Clipboard content
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardContent {
    pub format: ClipboardFormat,
    pub data: Vec<u8>,
    pub timestamp: SystemTime,
    pub source: ClipboardSource,
}

impl ClipboardContent {
    pub fn new_text(text: String) -> Self {
        Self {
            format: ClipboardFormat::Text,
            data: text.into_bytes(),
            timestamp: SystemTime::now(),
            source: ClipboardSource::Unknown,
        }
    }

    pub fn new_html(html: String) -> Self {
        Self {
            format: ClipboardFormat::Html,
            data: html.into_bytes(),
            timestamp: SystemTime::now(),
            source: ClipboardSource::Unknown,
        }
    }

    pub fn new_image(data: Vec<u8>) -> Self {
        Self {
            format: ClipboardFormat::Image,
            data,
            timestamp: SystemTime::now(),
            source: ClipboardSource::Unknown,
        }
    }

    pub fn new_uri_list(uris: Vec<String>) -> Self {
        Self {
            format: ClipboardFormat::UriList,
            data: uris.join("\n").into_bytes(),
            timestamp: SystemTime::now(),
            source: ClipboardSource::Unknown,
        }
    }

    pub fn as_text(&self) -> Option<String> {
        if self.format == ClipboardFormat::Text {
            String::from_utf8(self.data.clone()).ok()
        } else {
            None
        }
    }
}

/// Clipboard source
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardSource {
    Wayland,
    Android,
    Unknown,
}

/// Clipboard configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardConfig {
    pub max_size_bytes: usize,
    pub sync_interval_ms: u64,
    pub supported_formats: Vec<ClipboardFormat>,
    pub sync_direction: SyncDirection,
    pub conflict_resolution: ConflictResolution,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            max_size_bytes: 10 * 1024 * 1024, // 10 MB
            sync_interval_ms: 500,
            supported_formats: vec![
                ClipboardFormat::Text,
                ClipboardFormat::Html,
                ClipboardFormat::Image,
                ClipboardFormat::UriList,
            ],
            sync_direction: SyncDirection::Bidirectional,
            conflict_resolution: ConflictResolution::NewestWins,
        }
    }
}

/// Clipboard bridge main entry point
pub struct ClipboardBridge {
    wayland_clipboard: Arc<WaylandClipboard>,
    android_clipboard: Arc<AndroidClipboard>,
    sync_manager: Arc<SyncManager>,
    config: ClipboardConfig,
    running: Arc<AtomicBool>,
}

impl ClipboardBridge {
    pub fn new(config: ClipboardConfig) -> Result<Self, ClipboardBridgeError> {
        let wayland_clipboard = Arc::new(WaylandClipboard::new()?);
        let android_clipboard = Arc::new(AndroidClipboard::new()?);
        let sync_manager = Arc::new(SyncManager::new(config.clone()));

        Ok(Self {
            wayland_clipboard,
            android_clipboard,
            sync_manager,
            config,
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    pub async fn start(&self) -> Result<(), ClipboardBridgeError> {
        info!("Starting Clipboard Bridge");
        self.running.store(true, Ordering::Relaxed);

        // Start sync loop
        let sync_manager = self.sync_manager.clone();
        let running = self.running.clone();
        let interval = self.config.sync_interval_ms;

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(interval));
            while running.load(Ordering::Relaxed) {
                interval.tick().await;
                if let Err(e) = sync_manager.sync_once().await {
                    warn!("Clipboard sync error: {}", e);
                }
            }
        });

        info!("Clipboard Bridge started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), ClipboardBridgeError> {
        self.running.store(false, Ordering::Relaxed);
        info!("Clipboard Bridge stopped");
        Ok(())
    }

    pub async fn get_content(&self) -> Result<Option<ClipboardContent>, ClipboardBridgeError> {
        // Try Wayland first, then Android
        if let Some(content) = self.wayland_clipboard.get_content().await? {
            return Ok(Some(content));
        }
        self.android_clipboard.get_content().await
    }

    pub async fn set_content(&self, content: ClipboardContent) -> Result<(), ClipboardBridgeError> {
        // Write to both clipboards
        self.wayland_clipboard.set_content(content.clone()).await?;
        self.android_clipboard.set_content(content).await?;
        Ok(())
    }
}

/// Wayland clipboard interface
pub struct WaylandClipboard {
    // In a real implementation, this would hold a Wayland connection
    // and data device/primary selection handles
}

impl WaylandClipboard {
    pub fn new() -> Result<Self, ClipboardBridgeError> {
        // In a real implementation, this would connect to Wayland
        // For now, return a stub
        Ok(Self {})
    }

    pub async fn get_content(&self) -> Result<Option<ClipboardContent>, ClipboardBridgeError> {
        // In a real implementation, this would read from Wayland data device
        Ok(None)
    }

    pub async fn set_content(
        &self,
        _content: ClipboardContent,
    ) -> Result<(), ClipboardBridgeError> {
        // In a real implementation, this would write to Wayland data device
        Ok(())
    }
}

impl Default for WaylandClipboard {
    fn default() -> Self {
        Self::new().unwrap()
    }
}

/// Android clipboard interface
pub struct AndroidClipboard {
    // In a real implementation, this would hold a connection to Android's clipboard service
    // via JNI or a native daemon
}

impl AndroidClipboard {
    pub fn new() -> Result<Self, ClipboardBridgeError> {
        Ok(Self {})
    }

    pub async fn get_content(&self) -> Result<Option<ClipboardContent>, ClipboardBridgeError> {
        // In a real implementation, this would query Android's clipboard service
        Ok(None)
    }

    pub async fn set_content(
        &self,
        _content: ClipboardContent,
    ) -> Result<(), ClipboardBridgeError> {
        // In a real implementation, this would write to Android's clipboard service
        Ok(())
    }
}

impl Default for AndroidClipboard {
    fn default() -> Self {
        Self::new().unwrap()
    }
}

/// Sync manager for clipboard synchronization
pub struct SyncManager {
    last_wayland_content: Option<ClipboardContent>,
    last_android_content: Option<ClipboardContent>,
    sync_direction: SyncDirection,
    conflict_resolution: ConflictResolution,
    last_sync: SystemTime,
    config: SyncConfig,
}

/// Synchronization direction
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncDirection {
    Bidirectional,
    WaylandToAndroid,
    AndroidToWayland,
}

impl Default for SyncDirection {
    fn default() -> Self {
        SyncDirection::Bidirectional
    }
}

/// Conflict resolution strategy
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictResolution {
    WaylandWins,
    AndroidWins,
    NewestWins,
    Manual,
}

impl Default for ConflictResolution {
    fn default() -> Self {
        ConflictResolution::NewestWins
    }
}

/// Synchronization configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    pub sync_interval_ms: u64,
    pub max_size_bytes: usize,
    pub sync_direction: SyncDirection,
    pub conflict_resolution: ConflictResolution,
    pub formats: Vec<ClipboardFormat>,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            sync_interval_ms: 500,
            max_size_bytes: 10 * 1024 * 1024, // 10 MB
            sync_direction: SyncDirection::Bidirectional,
            conflict_resolution: ConflictResolution::NewestWins,
            formats: vec![
                ClipboardFormat::Text,
                ClipboardFormat::Html,
                ClipboardFormat::Image,
                ClipboardFormat::UriList,
            ],
        }
    }
}

impl SyncManager {
    pub fn new(config: ClipboardConfig) -> Self {
        Self {
            last_wayland_content: None,
            last_android_content: None,
            sync_direction: config.sync_direction,
            conflict_resolution: config.conflict_resolution,
            last_sync: SystemTime::now(),
            config: SyncConfig::default(),
        }
    }

    pub async fn sync_once(&self) -> Result<(), ClipboardBridgeError> {
        // This would be implemented with actual clipboard backends
        Ok(())
    }
}

impl Default for SyncManager {
    fn default() -> Self {
        Self::new(ClipboardConfig::default())
    }
}
