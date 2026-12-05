//! DRM (Direct Rendering Manager) module for MAI Graphics Bridge
//!
//! This module provides a compatibility layer over the new DRM/GBM backend.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use crate::{
    BufferConfig, BufferHandle, BufferUsage, DrmFormat, GraphicsBridgeConfig, GraphicsBridgeError,
    Size,
};

/// DRM Manager for graphics operations
///
/// This is a compatibility wrapper around the real DRM/GBM backend.
pub struct DrmManager {
    backend: Option<Arc<crate::backend::DrmGbmBackend>>,
    device_path: String,
    initialized: std::sync::atomic::AtomicBool,
    connected: std::sync::atomic::AtomicBool,
}

impl DrmManager {
    pub fn new(config: &crate::GraphicsBridgeConfig) -> Result<Self, crate::GraphicsBridgeError> {
        Ok(Self {
            backend: None, // Will be set by GraphicsBridge
            device_path: config.drm_device.clone(),
            initialized: std::sync::atomic::AtomicBool::new(false),
            connected: std::sync::atomic::AtomicBool::new(false),
        })
    }

    pub fn set_backend(&mut self, backend: Arc<crate::backend::DrmGbmBackend>) {
        self.backend = Some(backend);
    }

    pub async fn initialize(&self) -> Result<(), crate::GraphicsBridgeError> {
        info!("Initializing DRM manager for device: {}", self.device_path);

        if let Some(backend) = &self.backend {
            // Backend is already initialized
            info!("DRM backend already initialized");
        } else {
            warn!("No DRM backend available, using stub");
        }

        Ok(())
    }

    pub async fn create_buffer(
        &self,
        config: crate::BufferConfig,
    ) -> Result<crate::BufferHandle, crate::GraphicsBridgeError> {
        if let Some(backend) = &self.backend {
            return backend.create_buffer(config);
        }

        // Refuse to fabricate a buffer descriptor. A previous fallback returned
        // fd 0, which could silently alias stdin and is never a valid DMA-BUF.
        Err(crate::GraphicsBridgeError::BufferAllocationFailed(
            "no DRM/GBM backend attached; cannot allocate a real buffer".to_string(),
        ))
    }

    pub async fn get_gpu_stats(&self) -> Result<crate::GpuStats, crate::GraphicsBridgeError> {
        if let Some(backend) = &self.backend {
            return backend.get_gpu_stats();
        }
        Ok(crate::GpuStats::default())
    }

    pub fn is_connected(&self) -> bool {
        self.backend.is_some()
    }

    pub fn device_path(&self) -> &str {
        &self.device_path
    }
}

/// DRM device information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrmDeviceInfo {
    pub path: String,
    pub driver: String,
    pub driver_version: String,
    pub capabilities: Vec<String>,
}
