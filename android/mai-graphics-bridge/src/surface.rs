//! Surface module for MAI Graphics Bridge

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use super::{
    DamageRegion, DrmFormat, GraphicsBridgeConfig, GraphicsBridgeError, Size, SurfaceHandle,
    SurfaceId,
};

/// Surface Manager for Wayland surface management
pub struct SurfaceManager {
    config: super::GraphicsBridgeConfig,
    surfaces:
        std::sync::Arc<tokio::sync::RwLock<std::collections::HashMap<u64, super::SurfaceHandle>>>,
    next_surface_id: std::sync::atomic::AtomicU64,
    initialized: std::sync::atomic::AtomicBool,
}

impl SurfaceManager {
    pub fn new(config: &super::GraphicsBridgeConfig) -> Result<Self, super::GraphicsBridgeError> {
        Ok(Self {
            config: config.clone(),
            surfaces: std::sync::Arc::new(tokio::sync::RwLock::new(
                std::collections::HashMap::new(),
            )),
            next_surface_id: std::sync::atomic::AtomicU64::new(1),
            initialized: std::sync::atomic::AtomicBool::new(false),
        })
    }

    pub async fn initialize(&self) -> Result<(), super::GraphicsBridgeError> {
        info!("Initializing Surface manager");

        // self.initialized.store(true, Ordering::Relaxed);
        Ok(())
    }

    pub async fn create_surface(
        &self,
        size: super::Size,
        format: super::DrmFormat,
    ) -> Result<super::SurfaceHandle, super::GraphicsBridgeError> {
        let surface_id = self
            .next_surface_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let handle = super::SurfaceHandle {
            id: surface_id,
            width: size.width,
            height: size.height,
            format,
        };

        self.surfaces
            .write()
            .await
            .insert(surface_id, handle.clone());

        Ok(handle)
    }

    pub async fn destroy_surface(
        &self,
        surface_id: super::SurfaceId,
    ) -> Result<(), super::GraphicsBridgeError> {
        self.surfaces.write().await.remove(&surface_id.0);
        Ok(())
    }

    pub async fn get_surface(&self, surface_id: super::SurfaceId) -> Option<super::SurfaceHandle> {
        self.surfaces.read().await.get(&surface_id.0).cloned()
    }

    pub async fn resize_surface(
        &self,
        surface_id: super::SurfaceId,
        size: super::Size,
    ) -> Result<(), super::GraphicsBridgeError> {
        if let Some(mut surface) = self.surfaces.write().await.get_mut(&surface_id.0) {
            surface.width = size.width;
            surface.height = size.height;
        }
        Ok(())
    }

    pub async fn damage_surface(
        &self,
        surface_id: super::SurfaceId,
        damage: super::DamageRegion,
    ) -> Result<(), super::GraphicsBridgeError> {
        // Handle surface damage
        Ok(())
    }

    pub async fn is_supported(&self) -> bool {
        true
    }
}

impl Default for SurfaceManager {
    fn default() -> Self {
        Self {
            config: Default::default(),
            surfaces: std::sync::Arc::new(tokio::sync::RwLock::new(
                std::collections::HashMap::new(),
            )),
            next_surface_id: std::sync::atomic::AtomicU64::new(1),
            initialized: std::sync::atomic::AtomicBool::new(false),
        }
    }
}
