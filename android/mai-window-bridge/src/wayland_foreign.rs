//! MAI Window Bridge - Wayland Foreign Surface Integration
//!
//! This module provides the Wayland foreign surface protocol integration
// for Android SurfaceControl surfaces.
//!
//! Note: Full Wayland foreign surface protocol implementation requires
//! proper integration with smithay-client-toolkit 0.15 APIs. This is a
//! minimal stub implementation for compilation purposes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use crate::{AndroidSurface, Size, SurfaceId, WindowBridgeError};
use anyhow::Result;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

/// Wayland foreign surface manager (stub implementation)
pub struct WaylandForeignManager {
    surfaces: Arc<RwLock<HashMap<u32, ForeignSurface>>>,
    next_surface_id: AtomicU32,
}

/// Foreign surface representation
#[derive(Debug)]
pub struct ForeignSurface {
    pub surface_id: u32,
    pub size: Size,
    pub scale_factor: f32,
    pub last_frame: SystemTime,
    pub buffer_scale: u32,
}

impl WaylandForeignManager {
    /// Create a new Wayland foreign surface manager
    pub fn new() -> Result<Self, anyhow::Error> {
        info!("Creating WaylandForeignManager (stub implementation)");
        Ok(Self {
            surfaces: Arc::new(RwLock::new(HashMap::new())),
            next_surface_id: AtomicU32::new(1),
        })
    }

    /// Create a new foreign surface for an Android app
    pub async fn create_foreign_surface(
        &self,
        app_id: &str,
        size: Size,
    ) -> Result<u32, anyhow::Error> {
        let surface_id = self.next_surface_id.fetch_add(1, Ordering::Relaxed);

        let surface = ForeignSurface {
            surface_id,
            size,
            scale_factor: 1.0,
            last_frame: SystemTime::now(),
            buffer_scale: 1,
        };

        self.surfaces.write().await.insert(surface_id, surface);
        info!("Created foreign surface {} for app {}", surface_id, app_id);
        Ok(surface_id)
    }

    /// Set the size of a foreign surface
    pub async fn set_surface_size(&self, surface_id: u32, size: Size) -> Result<(), anyhow::Error> {
        let mut surfaces = self.surfaces.write().await;
        if let Some(surface) = surfaces.get_mut(&surface_id) {
            surface.size = size;
        }
        Ok(())
    }

    /// Set the visibility of a foreign surface
    pub async fn set_surface_visible(
        &self,
        surface_id: u32,
        visible: bool,
    ) -> Result<(), anyhow::Error> {
        // Stub implementation
        Ok(())
    }

    /// Destroy a foreign surface
    pub async fn destroy_surface(&self, surface_id: u32) -> Result<(), anyhow::Error> {
        self.surfaces.write().await.remove(&surface_id);
        Ok(())
    }

    /// Get a reference to the surfaces map
    pub fn surfaces(&self) -> Arc<RwLock<HashMap<u32, ForeignSurface>>> {
        self.surfaces.clone()
    }
}

impl Default for WaylandForeignManager {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            surfaces: Arc::new(RwLock::new(HashMap::new())),
            next_surface_id: AtomicU32::new(1),
        })
    }
}
