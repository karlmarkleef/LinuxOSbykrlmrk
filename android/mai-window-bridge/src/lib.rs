//! MAI Window Bridge - Android SurfaceControl to Wayland Integration
//!
//! This crate provides the bridge between Android's SurfaceControl/SurfaceFlinger
// and Wayland's foreign surface protocol, enabling each Android application
// to appear as an independent Wayland window.

pub mod hyprland_ipc;
pub mod surface_control;
pub mod surface_sync;
pub mod wayland_foreign;
pub mod window_manager;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::window_manager::{WindowConfig, WindowState, WindowStateType, WindowSurface};

/// Result type for window bridge operations
pub type WindowBridgeResult<T> = Result<T, WindowBridgeError>;

/// Window Bridge specific errors
#[derive(Error, Debug)]
pub enum WindowBridgeError {
    #[error("Surface creation failed: {0}")]
    SurfaceCreationFailed(String),

    #[error("Wayland connection failed: {0}")]
    WaylandConnectionFailed(String),

    #[error("SurfaceControl creation failed: {0}")]
    SurfaceControlFailed(String),

    #[error("Surface not found: {0}")]
    SurfaceNotFound(String),

    #[error("Invalid surface state: {0}")]
    InvalidSurfaceState(String),

    #[error("Buffer allocation failed: {0}")]
    BufferAllocationFailed(String),

    #[error("Synchronization error: {0}")]
    SyncError(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("UUID error: {0}")]
    UuidError(#[from] uuid::Error),

    #[error("Invalid configuration: {0}")]
    ConfigError(String),
}

/// Surface identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SurfaceId(pub u64);

impl SurfaceId {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for SurfaceId {
    fn default() -> Self {
        Self::new()
    }
}

/// Surface dimensions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub fn aspect_ratio(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }
}

impl Default for Size {
    fn default() -> Self {
        Size {
            width: 800,
            height: 600,
        }
    }
}

/// Position on screen
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

impl Position {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

impl Default for Position {
    fn default() -> Self {
        Position { x: 0, y: 0 }
    }
}

/// Surface transform/rotation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transform {
    Normal,
    Rotated90,
    Rotated180,
    Rotated270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Default for Transform {
    fn default() -> Self {
        Transform::Normal
    }
}

/// Surface configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceConfig {
    pub size: Size,
    pub scale_factor: f32,
    pub transform: Transform,
    pub alpha: f32,
    pub visible: bool,
    pub z_order: i32,
}

impl Default for SurfaceConfig {
    fn default() -> Self {
        Self {
            size: Size::default(),
            scale_factor: 1.0,
            transform: Transform::Normal,
            alpha: 1.0,
            visible: true,
            z_order: 0,
        }
    }
}

/// Android surface representation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidSurface {
    pub surface_id: SurfaceId,
    pub app_id: String,
    pub config: SurfaceConfig,
    pub surface_control_handle: Option<u64>, // Opaque handle to SurfaceControl
    pub wayland_surface_id: Option<u32>,     // Wayland surface ID
    pub last_frame_time: SystemTime,
    pub frame_count: u64,
    pub damage_region: Option<DamageRegion>,
}

impl AndroidSurface {
    pub fn new(app_id: String, config: SurfaceConfig) -> Self {
        Self {
            surface_id: SurfaceId::new(),
            app_id,
            config,
            surface_control_handle: None,
            wayland_surface_id: None,
            last_frame_time: SystemTime::now(),
            frame_count: 0,
            damage_region: None,
        }
    }

    pub fn set_size(&mut self, size: Size) {
        self.config.size = size;
    }

    pub fn set_transform(&mut self, transform: Transform) {
        self.config.transform = transform;
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.config.scale_factor = scale.max(0.1).min(10.0);
    }

    pub fn set_alpha(&mut self, alpha: f32) {
        self.config.alpha = alpha.clamp(0.0, 1.0);
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.config.visible = visible;
    }

    pub fn set_position(&mut self, x: i32, y: i32) {
        // Position is managed by the window manager
    }

    pub fn mark_damage(&mut self, region: DamageRegion) {
        self.damage_region = Some(region);
    }

    pub fn frame_submitted(&mut self) {
        self.last_frame_time = SystemTime::now();
        self.frame_count += 1;
    }
}

/// Damage region for partial updates
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageRegion {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl DamageRegion {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn full_surface(size: Size) -> Self {
        Self {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        }
    }

    pub fn union(&self, other: &DamageRegion) -> DamageRegion {
        let x1 = self.x.min(other.x);
        let y1 = self.y.min(other.y);
        let x2 = (self.x + self.width as i32).max(other.x + other.width as i32);
        let y2 = (self.y + self.height as i32).max(other.y + other.height as i32);

        DamageRegion {
            x: x1,
            y: y1,
            width: (x2 - x1) as u32,
            height: (y2 - y1) as u32,
        }
    }

    pub fn intersects(&self, other: &DamageRegion) -> bool {
        self.x < other.x + other.width as i32
            && other.x < self.x + self.width as i32
            && self.y < other.y + other.height as i32
            && other.y < self.y + self.height as i32
    }
}

/// Window identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowId(pub u64);

impl WindowId {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for WindowId {
    fn default() -> Self {
        Self::new()
    }
}

/// MAI Window Bridge main entry point
pub struct WindowBridge {
    surface_manager: Arc<surface_control::SurfaceControlManager>,
    sync_manager: Arc<surface_sync::SurfaceSyncManager>,
    window_manager: Arc<window_manager::WindowManager>,
    running: Arc<std::sync::atomic::AtomicBool>,
}

impl WindowBridge {
    pub fn new(hyprland_socket: String) -> Result<Self, WindowBridgeError> {
        let surface_manager = Arc::new(surface_control::SurfaceControlManager::new());
        let (sync_manager, _rx) =
            surface_sync::SurfaceSyncManager::new(surface_sync::SyncConfig::default());
        let sync_manager = Arc::new(sync_manager);
        let window_manager =
            window_manager::WindowManager::new("/run/hyprland/hyprland.sock".to_string());

        Ok(Self {
            surface_manager,
            sync_manager,
            window_manager: Arc::new(window_manager),
            running: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        })
    }

    pub async fn start(&self) -> Result<(), WindowBridgeError> {
        info!("Starting MAI Window Bridge");

        // Start sync manager
        let sync_manager = self.sync_manager.clone();
        tokio::spawn(async move {
            if let Err(e) = sync_manager.run().await {
                error!("Sync manager error: {}", e);
            }
        });

        info!("MAI Window Bridge started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), WindowBridgeError> {
        info!("Stopping MAI Window Bridge");
        self.running.store(false, Ordering::Relaxed);
        self.sync_manager.shutdown();
        Ok(())
    }

    /// Create a new Android app window
    pub async fn create_app_window(
        &self,
        app_id: &str,
        size: Size,
        position: Option<Position>,
        title: String,
    ) -> Result<WindowId, WindowBridgeError> {
        let surface_id = self
            .surface_manager
            .create_surface(
                app_id,
                SurfaceConfig {
                    size,
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))?;

        // Initialize Hyprland IPC connection if not already done.
        let _ = self.window_manager.init_hyprland_ipc().await;

        let window_id = self
            .window_manager
            .create_window(
                app_id,
                WindowConfig {
                    size,
                    position: position.unwrap_or_default(),
                    title,
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))?;

        // Register surface with sync manager
        self.sync_manager.register_surface(window_id).await;

        info!(
            "Created window {:?} for app {} with surface {:?}",
            window_id, app_id, window_id
        );
        Ok(window_id)
    }

    /// Resize an app window
    pub async fn resize_window(
        &self,
        window_id: WindowId,
        size: Size,
    ) -> Result<(), WindowBridgeError> {
        self.window_manager
            .resize_window(window_id, size)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))?;

        self.sync_manager.schedule_resize(window_id, size).await;
        Ok(())
    }

    /// Move window
    pub async fn move_window(
        &self,
        window_id: WindowId,
        x: i32,
        y: i32,
    ) -> Result<(), WindowBridgeError> {
        self.window_manager
            .movewindow(window_id, Position { x, y })
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Set window title
    pub async fn set_title(
        &self,
        window_id: WindowId,
        title: String,
    ) -> Result<(), WindowBridgeError> {
        self.window_manager
            .set_title(window_id, title)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Set window fullscreen
    pub async fn set_fullscreen(
        &self,
        window_id: WindowId,
        fullscreen: bool,
    ) -> Result<(), WindowBridgeError> {
        self.window_manager
            .set_fullscreen(window_id, fullscreen)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Set window opacity
    pub async fn set_opacity(
        &self,
        window_id: WindowId,
        opacity: f32,
    ) -> Result<(), WindowBridgeError> {
        self.window_manager
            .set_opacity(window_id, opacity)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Close window
    pub async fn close_window(&self, window_id: WindowId) -> Result<(), WindowBridgeError> {
        self.window_manager
            .destroy_window(window_id)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Minimize window
    pub async fn minimize_window(&self, window_id: WindowId) -> Result<(), WindowBridgeError> {
        self.window_manager
            .minimize(window_id)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Maximize window
    pub async fn maximize_window(&self, window_id: WindowId) -> Result<(), WindowBridgeError> {
        self.window_manager
            .maximize(window_id)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Focus window
    pub async fn focus_window(&self, window_id: WindowId) -> Result<(), WindowBridgeError> {
        self.window_manager
            .focus(window_id)
            .await
            .map_err(|e| WindowBridgeError::ConfigError(e.to_string()))
    }

    /// Get window info
    pub async fn get_window_info(&self, window_id: WindowId) -> Option<WindowState> {
        self.window_manager.get_window(window_id).await
    }

    /// List all windows
    pub async fn list_windows(&self) -> Vec<WindowId> {
        self.window_manager.list_windows().await
    }

    /// Schedule damage region for a surface
    pub async fn damage_region(&self, window_id: WindowId, region: DamageRegion) {
        self.sync_manager.schedule_damage(window_id, region).await;
    }

    /// Schedule surface resize
    pub async fn schedule_resize(&self, window_id: WindowId, size: Size) {
        self.sync_manager.schedule_resize(window_id, size).await;
    }

    /// Schedule surface transform
    pub async fn schedule_transform(&self, window_id: WindowId, transform: Transform) {
        self.sync_manager
            .schedule_transform(window_id, transform)
            .await;
    }

    /// Set surface alpha
    pub async fn set_alpha(&self, window_id: WindowId, alpha: f32) {
        self.sync_manager.set_alpha(window_id, alpha).await;
    }

    /// Set surface visibility
    pub async fn set_visible(&self, window_id: WindowId, visible: bool) {
        self.sync_manager.set_visible(window_id, visible).await;
    }

    /// Set surface layer (z-order)
    pub async fn set_layer(&self, window_id: WindowId, layer: i32) {
        self.sync_manager.set_layer(window_id, layer).await;
    }
}
