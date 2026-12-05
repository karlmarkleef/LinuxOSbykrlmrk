//! Window Manager - manages Android app windows in Hyprland

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::{
    AndroidSurface, DamageRegion, Position, Size, SurfaceConfig, SurfaceId, Transform,
    WindowBridgeError, WindowId, hyprland_ipc::HyprlandEvent, hyprland_ipc::HyprlandIPC,
    hyprland_ipc::dispatch_command,
};

/// Window Manager - manages Android app windows in Hyprland
pub struct WindowManager {
    windows: Arc<RwLock<HashMap<WindowId, WindowState>>>,
    surfaces: Arc<RwLock<HashMap<SurfaceId, WindowSurface>>>,
    app_windows: Arc<RwLock<HashMap<String, Vec<WindowId>>>>,
    window_addresses: Arc<RwLock<HashMap<WindowId, String>>>,
    next_window_id: AtomicU64,
    next_surface_id: AtomicU64,
    hyprland_socket: String,
    hyprland_ipc: Arc<RwLock<Option<Arc<HyprlandIPC>>>>,
}

impl WindowManager {
    pub fn new(hyprland_socket: String) -> Self {
        Self {
            windows: Arc::new(RwLock::new(HashMap::new())),
            surfaces: Arc::new(RwLock::new(HashMap::new())),
            app_windows: Arc::new(RwLock::new(HashMap::new())),
            window_addresses: Arc::new(RwLock::new(HashMap::new())),
            next_window_id: AtomicU64::new(1),
            next_surface_id: AtomicU64::new(1),
            hyprland_socket,
            hyprland_ipc: Arc::new(RwLock::new(None)),
        }
    }

    /// Initialize the Hyprland IPC connection.
    pub async fn init_hyprland_ipc(&self) -> Result<(), WindowManagerError> {
        match HyprlandIPC::new() {
            Ok(ipc) => match ipc.connect().await {
                Ok(()) => {
                    info!("Connected to Hyprland IPC");
                    *self.hyprland_ipc.write().await = Some(Arc::new(ipc));
                    Ok(())
                }
                Err(e) => {
                    warn!("Failed to connect to Hyprland IPC: {e}");
                    Err(WindowManagerError::HyprlandIpcError(format!("{e}")))
                }
            },
            Err(e) => {
                warn!("No Hyprland instance detected: {e}");
                Err(WindowManagerError::HyprlandIpcError(format!("{e}")))
            }
        }
    }

    /// Get the Hyprland IPC client, if connected.
    pub async fn ipc(&self) -> Option<Arc<HyprlandIPC>> {
        self.hyprland_ipc.read().await.clone()
    }

    /// Map a WindowId to a Hyprland window address.
    pub async fn map_window_address(&self, window_id: WindowId, address: String) {
        self.window_addresses
            .write()
            .await
            .insert(window_id, address);
    }

    /// Get the Hyprland window address for a WindowId, if known.
    pub async fn window_address(&self, window_id: WindowId) -> Option<String> {
        self.window_addresses.read().await.get(&window_id).cloned()
    }

    /// Create a new window for an Android app
    pub async fn create_window(
        &self,
        app_id: &str,
        config: WindowConfig,
    ) -> Result<WindowId, WindowManagerError> {
        let window_id = WindowId::new();
        let surface_id = SurfaceId::new();

        let window_state = WindowState::new(window_id, app_id.to_string(), config.clone());

        let window_surface = WindowSurface {
            surface_id,
            window_id,
            config: SurfaceConfig {
                size: config.size,
                ..Default::default()
            },
            created_at: SystemTime::now(),
        };

        self.windows.write().await.insert(window_id, window_state);
        self.surfaces
            .write()
            .await
            .insert(surface_id, window_surface);
        self.app_windows
            .write()
            .await
            .entry(app_id.to_string())
            .or_default()
            .push(window_id);

        info!("Created window {:?} for app {}", window_id, app_id);

        // Attempt to connect to Hyprland IPC if not already connected.
        if self.hyprland_ipc.read().await.is_none() {
            let _ = self.init_hyprland_ipc().await;
        }

        // If we have an IPC connection, subscribe to window events to track
        // Hyprland window addresses.
        if let Some(ipc) = self.hyprland_ipc.read().await.as_ref() {
            let window_id_clone = window_id;
            let app_id_clone = app_id.to_string();
            let addresses = self.window_addresses.clone();
            let ipc_clone = ipc.clone();

            tokio::spawn(async move {
                let _ = ipc_clone.subscribe("window", move |event| {
                    if let super::hyprland_ipc::HyprlandEvent::WindowOpen { address, .. } = event {
                        // In a real implementation, we'd match the Wayland surface
                        // to the Hyprland window address here. For now, log it.
                        debug!("Hyprland window event: address={address}");
                        let _ = addresses;
                        let _ = window_id_clone;
                        let _ = app_id_clone;
                    }
                });
            });
        }

        Ok(window_id)
    }

    pub async fn resize_window(
        &self,
        window_id: WindowId,
        size: Size,
    ) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.config.size = size;
        }
        Ok(())
    }

    pub async fn movewindow(
        &self,
        window_id: WindowId,
        position: Position,
    ) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.config.position = position;
        }

        // Dispatch Hyprland movewindow command if we have an address.
        if let Some(ipc) = self.hyprland_ipc.read().await.as_ref() {
            if let Some(addr) = self.window_addresses.read().await.get(&window_id) {
                let _ = dispatch_command(
                    ipc,
                    &format!(
                        "movewindow address:{addr} exact {} {}",
                        position.x, position.y
                    ),
                )
                .await;
            }
        }

        Ok(())
    }

    pub async fn set_title(
        &self,
        window_id: WindowId,
        title: String,
    ) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.config.title = title;
        }
        Ok(())
    }

    pub async fn set_fullscreen(
        &self,
        window_id: WindowId,
        fullscreen: bool,
    ) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.config.fullscreen = fullscreen;
            window.state = if fullscreen {
                WindowStateType::Fullscreen
            } else {
                WindowStateType::Mapped
            };
        }

        // Dispatch Hyprland fullscreen command if we have an address.
        if let Some(ipc) = self.hyprland_ipc.read().await.as_ref() {
            if let Some(addr) = self.window_addresses.read().await.get(&window_id) {
                let toggle = if fullscreen { "1" } else { "0" };
                let _ = dispatch_command(ipc, &format!("fullscreen address:{addr} {toggle}")).await;
            }
        }

        Ok(())
    }

    pub async fn set_opacity(
        &self,
        window_id: WindowId,
        opacity: f32,
    ) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.config.opacity = opacity.clamp(0.0, 1.0);
        }
        Ok(())
    }

    pub async fn destroy_window(&self, window_id: WindowId) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.remove(&window_id) {
            self.surfaces.write().await.remove(&window.surface_id);
            if let Some(app_windows) = self.app_windows.write().await.get_mut(&window.app_id) {
                app_windows.retain(|&id| id != window_id);
            }
            self.window_addresses.write().await.remove(&window_id);

            // Dispatch Hyprland kill command if we have an address.
            if let Some(ipc) = self.hyprland_ipc.read().await.as_ref() {
                if let Some(addr) = self.window_addresses.read().await.get(&window_id) {
                    let _ = dispatch_command(ipc, &format!("killwindow address:{addr}")).await;
                }
            }
        }
        Ok(())
    }

    pub async fn minimize(&self, window_id: WindowId) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.state = WindowStateType::Minimized;
        }
        Ok(())
    }

    pub async fn maximize(&self, window_id: WindowId) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.state = WindowStateType::Maximized;
        }
        Ok(())
    }

    pub async fn focus(&self, window_id: WindowId) -> Result<(), WindowManagerError> {
        if let Some(window) = self.windows.write().await.get_mut(&window_id) {
            window.state = WindowStateType::Focused;
        }

        // Dispatch Hyprland focus command if we have an address.
        if let Some(ipc) = self.hyprland_ipc.read().await.as_ref() {
            if let Some(addr) = self.window_addresses.read().await.get(&window_id) {
                let _ = dispatch_command(ipc, &format!("focuswindow address:{addr}")).await;
            }
        }

        Ok(())
    }

    pub async fn get_window(&self, window_id: WindowId) -> Option<WindowState> {
        self.windows.read().await.get(&window_id).cloned()
    }

    pub async fn list_windows(&self) -> Vec<WindowId> {
        self.windows.read().await.keys().cloned().collect()
    }
}

/// Window command for async processing
#[derive(Debug)]
pub enum WindowCommand {
    CreateWindow {
        app_id: String,
        config: WindowConfig,
        response_tx: tokio::sync::oneshot::Sender<Result<WindowId, WindowManagerError>>,
    },
    ResizeWindow {
        window_id: WindowId,
        size: Size,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    MoveWindow {
        window_id: WindowId,
        position: Position,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    SetTitle {
        window_id: WindowId,
        title: String,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    SetFullscreen {
        window_id: WindowId,
        fullscreen: bool,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    SetOpacity {
        window_id: WindowId,
        opacity: f32,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    DestroyWindow {
        window_id: WindowId,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    Minimize {
        window_id: WindowId,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    Maximize {
        window_id: WindowId,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    Focus {
        window_id: WindowId,
        response_tx: tokio::sync::oneshot::Sender<Result<(), WindowManagerError>>,
    },
    GetWindow {
        window_id: WindowId,
        response_tx: tokio::sync::oneshot::Sender<Option<WindowState>>,
    },
    ListWindows {
        response_tx: tokio::sync::oneshot::Sender<Vec<WindowId>>,
    },
    Shutdown,
}

/// Window Manager specific errors
#[derive(Error, Debug)]
pub enum WindowManagerError {
    #[error("Window not found: {0:?}")]
    WindowNotFound(WindowId),

    #[error("Surface not found: {0:?}")]
    SurfaceNotFound(SurfaceId),

    #[error("Hyprland IPC error: {0}")]
    HyprlandIpcError(String),

    #[error("Invalid window state: {0}")]
    InvalidState(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),
}

/// Window state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowState {
    pub window_id: WindowId,
    pub surface_id: SurfaceId,
    pub app_id: String,
    pub config: WindowConfig,
    pub state: WindowStateType,
    pub created_at: SystemTime,
    pub last_activity: SystemTime,
}

impl WindowState {
    pub fn new(window_id: WindowId, app_id: String, config: WindowConfig) -> Self {
        Self {
            window_id,
            surface_id: SurfaceId::new(),
            app_id,
            config,
            state: WindowStateType::Created,
            created_at: SystemTime::now(),
            last_activity: SystemTime::now(),
        }
    }
}

/// Window state type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowStateType {
    Created,
    Mapped,
    Focused,
    Minimized,
    Maximized,
    Fullscreen,
    Closed,
}

/// Window configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowConfig {
    pub size: Size,
    pub position: Position,
    pub title: String,
    pub resizable: bool,
    pub fullscreen: bool,
    pub always_on_top: bool,
    pub decorations: bool,
    pub opacity: f32,
    pub workspace: Option<i32>,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            size: Size {
                width: 800,
                height: 600,
            },
            position: Position { x: 100, y: 100 },
            title: "Android App".to_string(),
            resizable: true,
            fullscreen: false,
            always_on_top: false,
            decorations: true,
            opacity: 1.0,
            workspace: None,
        }
    }
}

/// Window surface (links window to Android surface)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSurface {
    pub surface_id: SurfaceId,
    pub window_id: WindowId,
    pub config: SurfaceConfig,
    pub created_at: SystemTime,
}
