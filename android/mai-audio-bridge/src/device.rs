//! Audio device management

use crate::{
    AudioBridgeError, AudioBridgeResult, AudioDevice, AudioFormat, DeviceDirection, DeviceType,
};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::RwLock;
use uuid::Uuid;

/// Audio device manager
pub struct DeviceManager {
    devices: Arc<RwLock<HashMap<String, AudioDevice>>>,
    default_input: Arc<RwLock<Option<String>>>,
    default_output: Arc<RwLock<Option<String>>>,
}

impl DeviceManager {
    pub fn new() -> Self {
        Self {
            devices: Arc::new(RwLock::new(HashMap::new())),
            default_input: Arc::new(RwLock::new(None)),
            default_output: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn register_device(&self, device: AudioDevice) -> AudioBridgeResult<String> {
        let id = device.id.clone();
        self.devices.write().unwrap().insert(id.clone(), device);
        Ok(id)
    }

    pub async fn unregister_device(&self, device_id: &str) -> AudioBridgeResult<()> {
        self.devices.write().unwrap().remove(device_id);
        // Clear default if it was this device
        if self.default_input.read().unwrap().as_deref() == Some(device_id) {
            *self.default_input.write().unwrap() = None;
        }
        if self.default_output.read().unwrap().as_deref() == Some(device_id) {
            *self.default_output.write().unwrap() = None;
        }
        Ok(())
    }

    pub async fn get_device(&self, device_id: &str) -> Option<AudioDevice> {
        self.devices.read().unwrap().get(device_id).cloned()
    }

    pub async fn list_devices(&self) -> Vec<AudioDevice> {
        self.devices.read().unwrap().values().cloned().collect()
    }

    pub async fn list_input_devices(&self) -> Vec<AudioDevice> {
        self.devices
            .read()
            .unwrap()
            .values()
            .filter(|d| {
                d.direction == DeviceDirection::Input || d.direction == DeviceDirection::Duplex
            })
            .cloned()
            .collect()
    }

    pub async fn list_output_devices(&self) -> Vec<AudioDevice> {
        self.devices
            .read()
            .unwrap()
            .values()
            .filter(|d| {
                d.direction == DeviceDirection::Output || d.direction == DeviceDirection::Duplex
            })
            .cloned()
            .collect()
    }

    pub async fn set_default_input(&self, device_id: &str) -> AudioBridgeResult<()> {
        if !self.devices.read().unwrap().contains_key(device_id) {
            return Err(AudioBridgeError::DeviceNotFound(device_id.to_string()));
        }
        *self.default_input.write().unwrap() = Some(device_id.to_string());
        Ok(())
    }

    pub async fn set_default_output(&self, device_id: &str) -> AudioBridgeResult<()> {
        if !self.devices.read().unwrap().contains_key(device_id) {
            return Err(AudioBridgeError::DeviceNotFound(device_id.to_string()));
        }
        *self.default_output.write().unwrap() = Some(device_id.to_string());
        Ok(())
    }

    pub async fn get_default_input(&self) -> Option<AudioDevice> {
        let id = self.default_input.read().unwrap().clone()?;
        self.devices.read().unwrap().get(&id).cloned()
    }

    pub async fn get_default_output(&self) -> Option<AudioDevice> {
        let id = self.default_output.read().unwrap().clone()?;
        self.devices.read().unwrap().get(&id).cloned()
    }

    /// Get device by name (fuzzy match)
    pub async fn find_device(&self, name: &str) -> Option<AudioDevice> {
        self.devices
            .read()
            .unwrap()
            .values()
            .find(|d| d.name.contains(name) || d.id.contains(name))
            .cloned()
    }

    /// Update device properties
    pub async fn update_device(
        &self,
        device_id: &str,
        update: DeviceUpdate,
    ) -> AudioBridgeResult<()> {
        let mut devices = self.devices.write().unwrap();
        if let Some(device) = devices.get_mut(device_id) {
            if let Some(name) = update.name {
                device.name = name;
            }
            if let Some(description) = update.description {
                device.description = description;
            }
            if let Some(formats) = update.formats {
                device.formats = formats;
            }
            if let Some(default_format) = update.default_format {
                device.default_format = Some(default_format);
            }
            if let Some(properties) = update.properties {
                device.properties.extend(properties);
            }
            Ok(())
        } else {
            Err(AudioBridgeError::DeviceNotFound(device_id.to_string()))
        }
    }

    /// Get device count
    pub fn device_count(&self) -> usize {
        self.devices.read().unwrap().len()
    }

    /// Get device count by type
    pub async fn count_by_type(&self, device_type: DeviceType) -> usize {
        self.devices
            .read()
            .unwrap()
            .values()
            .filter(|d| d.device_type == device_type)
            .count()
    }
}

/// Device update structure
#[derive(Debug, Clone, Default)]
pub struct DeviceUpdate {
    pub name: Option<String>,
    pub description: Option<String>,
    pub formats: Option<Vec<AudioFormat>>,
    pub default_format: Option<AudioFormat>,
    pub properties: Option<std::collections::HashMap<String, String>>,
}

impl Default for DeviceManager {
    fn default() -> Self {
        Self::new()
    }
}
