//! DMA-BUF module for MAI Graphics Bridge
//!
//! This module provides DMA-BUF buffer sharing functionality using the real DRM/GBM backend.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{info, warn};

/// DMA-BUF Manager for buffer sharing
pub struct DmabufManager {
    backend: Option<Arc<crate::backend::DrmGbmBackend>>,
    config: super::GraphicsBridgeConfig,
    initialized: std::sync::atomic::AtomicBool,
}

impl DmabufManager {
    pub fn new(config: &super::GraphicsBridgeConfig) -> Result<Self, super::GraphicsBridgeError> {
        Ok(Self {
            backend: None,
            config: config.clone(),
            initialized: std::sync::atomic::AtomicBool::new(false),
        })
    }

    pub fn set_backend(&mut self, backend: Arc<crate::backend::DrmGbmBackend>) {
        self.backend = Some(backend);
    }

    pub async fn initialize(&self) -> Result<(), super::GraphicsBridgeError> {
        info!("Initializing DMA-BUF manager");

        if let Some(backend) = &self.backend {
            info!("DMA-BUF backend ready");
        } else {
            warn!("No DMA-BUF backend available; allocation/import will be rejected");
        }

        Ok(())
    }

    pub async fn create_buffer(
        &self,
        config: super::BufferConfig,
    ) -> Result<super::BufferHandle, super::GraphicsBridgeError> {
        if let Some(backend) = &self.backend {
            return backend.create_buffer(config);
        }

        // No backend means no real GBM allocation; never return a fake fd.
        Err(super::GraphicsBridgeError::BufferAllocationFailed(
            "no DRM/GBM backend attached; cannot allocate a real DMA-BUF".to_string(),
        ))
    }

    pub async fn import_dmabuf(
        &self,
        fd: i32,
        format: super::DrmFormat,
        size: super::Size,
        modifier: u64,
    ) -> Result<super::DmabufHandle, super::GraphicsBridgeError> {
        if fd < 0 {
            return Err(super::GraphicsBridgeError::DmabufImportFailed(format!(
                "invalid DMA-BUF fd: {fd}"
            )));
        }

        if let Some(backend) = &self.backend {
            return backend.import_dmabuf(fd, format, size, modifier);
        }

        // Without a DRM/GBM backend the descriptor cannot be imported; do not
        // pretend the import succeeded.
        Err(super::GraphicsBridgeError::DmabufImportFailed(
            "no DRM/GBM backend attached; cannot import DMA-BUF".to_string(),
        ))
    }

    pub async fn export_dmabuf(
        &self,
        handle: &super::BufferHandle,
    ) -> Result<super::DmabufExport, super::GraphicsBridgeError> {
        if let Some(backend) = &self.backend {
            return backend.export_dmabuf(handle);
        }

        // Exporting a BufferHandle that was not allocated by a real backend
        // would just duplicate an unverified raw fd. Reject it explicitly.
        Err(super::GraphicsBridgeError::BufferAllocationFailed(
            "no DRM/GBM backend attached; cannot export DMA-BUF".to_string(),
        ))
    }

    pub async fn is_supported(&self) -> bool {
        self.backend.is_some()
    }
}

impl Default for DmabufManager {
    fn default() -> Self {
        Self {
            backend: None,
            config: Default::default(),
            initialized: std::sync::atomic::AtomicBool::new(false),
        }
    }
}
