//! Waydroid Property Management

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use tokio::sync::RwLock;

use crate::cli::WaydroidCli;
use crate::error::WaydroidAdapterError;

/// Waydroid property cache with TTL
#[derive(Debug, Clone)]
pub struct PropertyCache {
    properties: Arc<RwLock<HashMap<String, CachedProperty>>>,
    ttl: Duration,
}

#[derive(Debug, Clone)]
struct CachedProperty {
    value: String,
    cached_at: SystemTime,
}

impl PropertyCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            properties: Arc::new(RwLock::new(HashMap::new())),
            ttl,
        }
    }

    pub async fn get(&self, key: &str) -> Option<String> {
        let props = self.properties.read().await;
        props.get(key).and_then(|cp| {
            if cp.cached_at.elapsed().unwrap_or(Duration::MAX) < self.ttl {
                Some(cp.value.clone())
            } else {
                None
            }
        })
    }

    pub async fn set(&self, key: &str, value: &str) {
        let mut props = self.properties.write().await;
        props.insert(
            key.to_string(),
            CachedProperty {
                value: value.to_string(),
                cached_at: SystemTime::now(),
            },
        );
    }

    pub async fn invalidate(&self, key: &str) {
        let mut props = self.properties.write().await;
        props.remove(key);
    }

    pub async fn clear(&self) {
        let mut props = self.properties.write().await;
        props.clear();
    }
}

/// Property manager for Waydroid
pub struct PropertyManager {
    cli: Arc<dyn WaydroidCli>,
    cache: PropertyCache,
    readonly_keys: Vec<String>,
}

impl PropertyManager {
    pub fn new(cli: Arc<dyn WaydroidCli>) -> Self {
        // Keys that should not be modified by MAI
        let readonly_keys = vec![
            "waydroid.version".to_string(),
            "waydroid.android_version".to_string(),
            "ro.build.version.sdk".to_string(),
            "ro.product.cpu.abi".to_string(),
        ];

        Self {
            cli,
            cache: PropertyCache::new(Duration::from_secs(60)),
            readonly_keys,
        }
    }

    /// Get a property value (with caching)
    pub async fn get(&self, key: &str) -> Result<Option<String>, WaydroidAdapterError> {
        // Check cache first
        if let Some(value) = self.cache.get(key).await {
            return Ok(Some(value));
        }

        // Fetch from Waydroid
        match self.cli.get_prop(key).await? {
            Some(value) => {
                self.cache.set(key, &value).await;
                Ok(Some(value))
            }
            None => Ok(None),
        }
    }

    /// Set a property value
    pub async fn set(&self, key: &str, value: &str) -> Result<(), WaydroidAdapterError> {
        // Check if key is readonly (all Android `ro.*` properties are read-only)
        if key.starts_with("ro.") || self.readonly_keys.iter().any(|k| k == key) {
            return Err(WaydroidAdapterError::PropSetFailed(format!(
                "Property '{}' is read-only",
                key
            )));
        }

        self.cli.set_prop(key, value).await?;
        self.cache.set(key, value).await;
        Ok(())
    }

    /// Get multiple properties at once
    pub async fn get_multiple(
        &self,
        keys: &[&str],
    ) -> Result<HashMap<String, Option<String>>, WaydroidAdapterError> {
        let mut result = HashMap::new();
        for key in keys {
            result.insert(key.to_string(), self.get(key).await?);
        }
        Ok(result)
    }

    /// Invalidate cache for a key
    pub async fn invalidate(&self, key: &str) {
        self.cache.invalidate(key).await;
    }

    /// Clear all cached properties
    pub async fn clear_cache(&self) {
        self.cache.clear().await;
    }

    /// Get all known Waydroid properties (from cache + fresh query)
    pub async fn get_all_known(&self) -> Result<HashMap<String, String>, WaydroidAdapterError> {
        let known_keys = [
            keys::MULTI_WINDOWS,
            keys::WIDTH,
            keys::HEIGHT,
            keys::CURSOR_ON_SUBSURFACE,
            keys::HARDWARE_GRALLOC,
            keys::HARDWARE_EGL,
            keys::GRALLOC_GBM_DEVICE,
            keys::GPU_MODE,
            keys::CAMERA_MODE,
            keys::GPS_MODE,
            keys::SENSORS_MODE,
            keys::CLIPBOARD_SYNC,
            keys::NOTIFICATION_SYNC,
            keys::FILE_SHARING,
            keys::NATIVE_BRIDGE,
        ];

        let mut result = HashMap::new();
        for key in known_keys {
            match self.get(key).await {
                Ok(Some(value)) => {
                    result.insert(key.to_string(), value);
                }
                Ok(None) | Err(WaydroidAdapterError::PropNotFound(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(result)
    }
}

/// Common Waydroid property keys
pub mod keys {
    pub const GPU_MODE: &str = "persist.waydroid.gpu_mode";
    pub const AUDIO_MODE: &str = "persist.waydroid.audio_mode";
    pub const CAMERA_MODE: &str = "persist.waydroid.camera_mode";
    pub const GPS_MODE: &str = "persist.waydroid.gps_mode";
    pub const SENSORS_MODE: &str = "persist.waydroid.sensors_mode";
    pub const NETWORK_MODE: &str = "persist.waydroid.network_mode";
    pub const STORAGE_MODE: &str = "persist.waydroid.storage_mode";
    /// Waydroid 1.6.x plural multi-window property key.
    pub const MULTI_WINDOWS: &str = "persist.waydroid.multi_windows";
    /// Alias retained for backward compatibility; resolves to Waydroid 1.6.x plural key.
    pub const MULTI_WINDOW: &str = MULTI_WINDOWS;
    pub const WIDTH: &str = "persist.waydroid.width";
    pub const HEIGHT: &str = "persist.waydroid.height";
    pub const CURSOR_ON_SUBSURFACE: &str = "persist.waydroid.cursor_on_subsurface";
    pub const CLIPBOARD_SYNC: &str = "persist.waydroid.clipboard_sync";
    pub const NOTIFICATION_SYNC: &str = "persist.waydroid.notification_sync";
    pub const FILE_SHARING: &str = "persist.waydroid.file_sharing";
    pub const NATIVE_BRIDGE: &str = "persist.waydroid.native_bridge";

    // Waydroid graphics/HAL properties
    pub const HARDWARE_GRALLOC: &str = "ro.hardware.gralloc";
    pub const HARDWARE_EGL: &str = "ro.hardware.egl";
    pub const GRALLOC_GBM_DEVICE: &str = "gralloc.gbm.device";

    // Android system properties
    pub const BUILD_VERSION_SDK: &str = "ro.build.version.sdk";
    pub const BUILD_VERSION_RELEASE: &str = "ro.build.version.release";
    pub const PRODUCT_CPU_ABI: &str = "ro.product.cpu.abi";
    pub const PRODUCT_CPU_ABI_LIST: &str = "ro.product.cpu.abilist";
    pub const PRODUCT_MODEL: &str = "ro.product.model";
    pub const PRODUCT_DEVICE: &str = "ro.product.device";
}

/// GPU mode values
pub mod gpu_mode {
    pub const VIRGL: &str = "virgl";
    pub const VIRGL_RENDERER: &str = "virgl_renderer";
    pub const VIRTIO_GPU: &str = "virtio_gpu";
    pub const VIRTIO_GPU_NATIVE: &str = "virtio_gpu_native";
    pub const HOST_PASSTHROUGH: &str = "host_passthrough";
    pub const NONE: &str = "none";
}

/// Audio mode values
pub mod audio_mode {
    pub const PIPEWIRE: &str = "pipewire";
    pub const PULSEAUDIO: &str = "pulseaudio";
    pub const NONE: &str = "none";
}

/// Camera mode values
pub mod camera_mode {
    pub const V4L2: &str = "v4l2";
    pub const NONE: &str = "none";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockCli;

    #[tokio::test]
    async fn property_manager_caches_values() {
        let mock = MockCli::new(crate::MockConfig::default());
        let mgr = PropertyManager::new(Arc::new(mock));

        // First call hits Waydroid
        let val1 = mgr.get("test.prop").await.unwrap();
        // Second call hits cache
        let val2 = mgr.get("test.prop").await.unwrap();

        assert_eq!(val1, val2);
    }

    #[tokio::test]
    async fn property_manager_rejects_readonly() {
        let mock = MockCli::new(crate::MockConfig::default());
        let mgr = PropertyManager::new(Arc::new(mock));

        let result = mgr.set("waydroid.version", "1.0.0").await;
        assert!(result.is_err());
        assert!(
            mgr.set("ro.product.cpu.abilist", "arm64-v8a")
                .await
                .is_err()
        );
    }
}
