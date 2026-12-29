//! Android system properties management

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{error, info};

use super::{AndroidPlatformConfig, AndroidPlatformError};

/// Android properties manager
pub struct PropertiesManager {
    config: AndroidPlatformConfig,
    properties: Arc<RwLock<HashMap<String, String>>>,
    persistent: Arc<RwLock<HashMap<String, String>>>,
    watchers: Arc<RwLock<HashMap<String, Vec<tokio::sync::mpsc::Sender<PropertyChange>>>>>,
    running: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyChange {
    pub key: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub timestamp: SystemTime,
}

#[derive(Error, Debug)]
pub enum PropertiesError {
    #[error("Property not found: {0}")]
    NotFound(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Invalid property name: {0}")]
    InvalidName(String),

    #[error("Property read-only: {0}")]
    ReadOnly(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),
}

impl PropertiesManager {
    pub fn new(config: &AndroidPlatformConfig) -> Result<Self, AndroidPlatformError> {
        Ok(Self {
            config: config.clone(),
            properties: Arc::new(RwLock::new(HashMap::new())),
            persistent: Arc::new(RwLock::new(HashMap::new())),
            watchers: Arc::new(RwLock::new(HashMap::new())),
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    pub async fn initialize(&self) -> Result<(), AndroidPlatformError> {
        info!("Initializing Properties Manager");

        // Load persistent properties
        self.load_persistent_properties().await?;

        // Set default properties
        self.set_default_properties().await?;

        self.running.store(true, Ordering::Relaxed);
        info!("Properties Manager initialized");
        Ok(())
    }

    async fn load_persistent_properties(&self) -> Result<(), AndroidPlatformError> {
        let props_file = PathBuf::from("/var/lib/mai/properties.json");
        if props_file.exists() {
            let data = tokio::fs::read_to_string(&props_file).await?;
            let props: HashMap<String, String> = serde_json::from_str(&data)?;
            *self.persistent.write().await = props;
        }
        Ok(())
    }

    async fn save_persistent_properties(&self) -> Result<(), AndroidPlatformError> {
        let props_file = PathBuf::from("/var/lib/mai/properties.json");
        tokio::fs::create_dir_all(props_file.parent().unwrap()).await?;
        let data = serde_json::to_string_pretty(&*self.persistent.read().await)?;
        tokio::fs::write(props_file, data).await?;
        Ok(())
    }

    async fn set_default_properties(&self) -> Result<(), AndroidPlatformError> {
        for (key, value) in default_android_properties() {
            self.set_property(&key, value).await?;
        }

        Ok(())
    }

    /// Get a property value
    pub async fn get_property(&self, key: &str) -> Option<String> {
        // Check runtime properties first
        if let Some(value) = self.properties.read().await.get(key) {
            return Some(value.clone());
        }

        // Fall back to persistent properties
        self.persistent.read().await.get(key).cloned()
    }

    /// Set a property value
    pub async fn set_property(&self, key: &str, value: String) -> Result<(), AndroidPlatformError> {
        // Validate property name
        if !Self::is_valid_property_name(key) {
            return Err(AndroidPlatformError::ConfigError(format!(
                "Invalid property name: {}",
                key
            )));
        }

        let old_value = self.get_property(key).await;

        // Check if property is read-only
        if Self::is_read_only(key) {
            return Err(AndroidPlatformError::ConfigError(format!(
                "Property '{}' is read-only",
                key
            )));
        }

        // Update runtime properties
        self.properties
            .write()
            .await
            .insert(key.to_string(), value.clone());

        // Persist if it's a persistent property
        if Self::is_persistent(key) {
            self.persistent
                .write()
                .await
                .insert(key.to_string(), value.clone());
            self.save_persistent_properties().await?;
        }

        // Notify watchers
        self.notify_watchers(key, None, Some(value)).await;

        Ok(())
    }

    /// Delete a property
    pub async fn delete_property(&self, key: &str) -> Result<(), AndroidPlatformError> {
        if Self::is_read_only(key) {
            return Err(AndroidPlatformError::ConfigError(format!(
                "Property '{}' is read-only",
                key
            )));
        }

        self.properties.write().await.remove(key);
        self.persistent.write().await.remove(key);
        self.save_persistent_properties().await?;
        self.notify_watchers(key, Some(String::new()), None).await;

        Ok(())
    }

    /// Check if property is read-only
    fn is_read_only(key: &str) -> bool {
        key.starts_with("ro.") || key.starts_with("ro.build.") || key.starts_with("ro.product.")
    }

    /// Check if property is persistent
    fn is_persistent(key: &str) -> bool {
        key.starts_with("persist.") || key.starts_with("ro.")
    }

    /// Validate property name
    fn is_valid_property_name(key: &str) -> bool {
        !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_alphanumeric() || c == '.' || c == '_')
            && !key.starts_with('.')
            && !key.ends_with('.')
    }

    /// Subscribe to property changes
    pub async fn watch_property(
        &self,
        key: &str,
    ) -> Result<tokio::sync::mpsc::Receiver<PropertyChange>, AndroidPlatformError> {
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        self.watchers
            .write()
            .await
            .entry(key.to_string())
            .or_default()
            .push(tx);
        Ok(rx)
    }

    /// Unwatch a property
    pub async fn unwatch_property(
        &self,
        key: &str,
        tx: tokio::sync::mpsc::Sender<PropertyChange>,
    ) -> Result<(), AndroidPlatformError> {
        self.watchers
            .write()
            .await
            .entry(key.to_string())
            .and_modify(|vec| vec.retain(|w| !w.same_channel(&tx)));
        Ok(())
    }

    /// Notify watchers of property change
    async fn notify_watchers(
        &self,
        key: &str,
        old_value: Option<String>,
        new_value: Option<String>,
    ) {
        let change = PropertyChange {
            key: key.to_string(),
            old_value,
            new_value,
            timestamp: SystemTime::now(),
        };

        if let Some(watchers) = self.watchers.read().await.get(key) {
            for watcher in watchers {
                let _ = watcher.try_send(change.clone());
            }
        }
    }

    /// Get all properties with prefix
    pub async fn get_properties_with_prefix(&self, prefix: &str) -> HashMap<String, String> {
        let mut result = HashMap::new();

        for (key, value) in self.properties.read().await.iter() {
            if key.starts_with(prefix) {
                result.insert(key.clone(), value.clone());
            }
        }

        for (key, value) in self.persistent.read().await.iter() {
            if key.starts_with(prefix) && !result.contains_key(key) {
                result.insert(key.clone(), value.clone());
            }
        }

        result
    }

    /// Get all properties
    pub async fn get_all_properties(&self) -> HashMap<String, String> {
        let mut result = HashMap::new();

        for (key, value) in self.persistent.read().await.iter() {
            result.insert(key.clone(), value.clone());
        }

        for (key, value) in self.properties.read().await.iter() {
            result.insert(key.clone(), value.clone());
        }

        result
    }
}

/// Static default Android 13 (SDK 33) x86_64/x86 system properties.
pub fn default_android_properties() -> HashMap<String, String> {
    let mut defaults = HashMap::new();
    defaults.insert("ro.product.name".to_string(), "Mark Linux".to_string());
    defaults.insert("ro.product.device".to_string(), "marklinux".to_string());
    defaults.insert("ro.product.model".to_string(), "Mark Linux".to_string());
    defaults.insert("ro.product.brand".to_string(), "Mark Linux".to_string());
    defaults.insert(
        "ro.product.manufacturer".to_string(),
        "Mark Linux Project".to_string(),
    );
    defaults.insert("ro.build.version.sdk".to_string(), "33".to_string());
    defaults.insert("ro.build.version.release".to_string(), "13".to_string());
    defaults.insert("ro.build.version.codename".to_string(), "REL".to_string());
    defaults.insert(
        "ro.build.version.incremental".to_string(),
        "201126_021".to_string(),
    );
    defaults.insert("ro.build.type".to_string(), "userdebug".to_string());
    defaults.insert("ro.build.tags".to_string(), "test-keys".to_string());
    defaults.insert(
        "ro.build.fingerprint".to_string(),
        "marklinux/marklinux/generic_x86_64:13/REL/201126_021:userdebug/test-keys".to_string(),
    );
    defaults.insert(
        "ro.build.description".to_string(),
        "generic_x86_64-userdebug 13 REL 201126_021 test-keys".to_string(),
    );
    defaults.insert("ro.product.cpu.abi".to_string(), "x86_64".to_string());
    defaults.insert(
        "ro.product.cpu.abilist".to_string(),
        "x86_64,x86".to_string(),
    );
    defaults.insert("ro.product.cpu.abilist32".to_string(), "x86".to_string());
    defaults.insert("ro.product.cpu.abilist64".to_string(), "x86_64".to_string());
    defaults.insert("ro.hardware".to_string(), "marklinux".to_string());
    defaults.insert("ro.revision".to_string(), "0".to_string());
    defaults.insert("ro.bootimage.build.date.utc".to_string(), "0".to_string());
    defaults.insert("ro.build.date.utc".to_string(), "0".to_string());
    defaults.insert("ro.bootloader".to_string(), "unknown".to_string());
    defaults.insert(
        "ro.hardware.audio.primary".to_string(),
        "marklinux".to_string(),
    );
    defaults.insert("ro.hardware.camera".to_string(), "marklinux".to_string());
    defaults.insert("ro.hardware.gps".to_string(), "marklinux".to_string());
    defaults.insert("ro.hardware.sensors".to_string(), "marklinux".to_string());
    defaults.insert("ro.hardware.vibrator".to_string(), "marklinux".to_string());
    defaults.insert("ro.kernel.qemu".to_string(), "0".to_string());
    defaults.insert("ro.kernel.qemu.gles".to_string(), "0".to_string());
    defaults.insert("ro.zygote".to_string(), "zygote64_32".to_string());
    defaults.insert("dalvik.vm.heapsize".to_string(), "512m".to_string());
    defaults.insert("dalvik.vm.heapstartsize".to_string(), "16m".to_string());
    defaults.insert("dalvik.vm.heapgrowthlimit".to_string(), "256m".to_string());
    defaults.insert(
        "dalvik.vm.heaptargetutilization".to_string(),
        "0.75".to_string(),
    );
    defaults.insert("dalvik.vm.heapminfree".to_string(), "4m".to_string());
    defaults.insert("dalvik.vm.heapmaxfree".to_string(), "8m".to_string());
    defaults.insert("ro.opengles.version".to_string(), "196610".to_string());
    defaults.insert("ro.sf.lcd_density".to_string(), "320".to_string());
    defaults.insert(
        "ro.sf.disable_triple_buffering".to_string(),
        "false".to_string(),
    );
    defaults.insert("debug.egl.hw".to_string(), "1".to_string());
    defaults.insert("debug.egl.profiler".to_string(), "0".to_string());
    defaults.insert("debug.hwui.renderer".to_string(), "skiagl".to_string());
    defaults.insert("debug.hwui.use_buffer_age".to_string(), "true".to_string());
    defaults.insert(
        "debug.hwui.render_dirty_regions".to_string(),
        "false".to_string(),
    );
    defaults.insert("debug.sf.disable_backpressure".to_string(), "1".to_string());
    defaults.insert("debug.sf.enable_hwc_vds".to_string(), "1".to_string());
    defaults.insert(
        "debug.sf.early_phase_offset_ns".to_string(),
        "500000".to_string(),
    );
    defaults.insert(
        "debug.sf.early_app_phase_offset_ns".to_string(),
        "500000".to_string(),
    );
    defaults.insert(
        "debug.sf.early_gl_phase_offset_ns".to_string(),
        "3000000".to_string(),
    );
    defaults.insert(
        "debug.sf.early_gl_app_phase_offset_ns".to_string(),
        "15000000".to_string(),
    );
    defaults
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_properties_match_android_13_sdk_33_x86_64_x86() {
        let props = default_android_properties();
        assert_eq!(
            props.get("ro.build.version.sdk").map(String::as_str),
            Some("33")
        );
        assert_eq!(
            props.get("ro.build.version.release").map(String::as_str),
            Some("13")
        );
        assert_eq!(
            props.get("ro.build.version.codename").map(String::as_str),
            Some("REL")
        );
        assert_eq!(
            props.get("ro.product.cpu.abi").map(String::as_str),
            Some("x86_64")
        );
        assert_eq!(
            props.get("ro.product.cpu.abilist").map(String::as_str),
            Some("x86_64,x86")
        );
        assert_eq!(
            props.get("ro.product.cpu.abilist32").map(String::as_str),
            Some("x86")
        );
        assert_eq!(
            props.get("ro.product.cpu.abilist64").map(String::as_str),
            Some("x86_64")
        );
        let fingerprint = props.get("ro.build.fingerprint").expect("fingerprint");
        assert!(fingerprint.contains(":13/REL/"));
        let description = props.get("ro.build.description").expect("description");
        assert!(description.contains(" 13 REL "));
    }
}
