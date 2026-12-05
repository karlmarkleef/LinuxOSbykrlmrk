//! Image management for Android platform

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::{AndroidPlatformConfig, AndroidPlatformError, Architecture, ImageInfo, LayerInfo};

/// Image manager for Android images
pub struct ImageManager {
    config: AndroidPlatformConfig,
    images: Arc<RwLock<HashMap<String, ImageInfo>>>,
    cache_dir: PathBuf,
    running: Arc<AtomicBool>,
}

impl ImageManager {
    pub fn new(config: &AndroidPlatformConfig) -> Result<Self, AndroidPlatformError> {
        Ok(Self {
            config: config.clone(),
            images: Arc::new(RwLock::new(HashMap::new())),
            cache_dir: PathBuf::from("/var/cache/mai/images"),
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    pub async fn initialize(&self) -> Result<(), AndroidPlatformError> {
        info!("Initializing Image Manager");

        tokio::fs::create_dir_all(&self.cache_dir).await?;

        // Load existing image metadata
        self.load_image_metadata().await?;

        self.running.store(true, Ordering::Relaxed);
        info!("Image Manager initialized");
        Ok(())
    }

    /// Load image metadata from cache
    async fn load_image_metadata(&self) -> Result<(), AndroidPlatformError> {
        let metadata_path = self.cache_dir.join("metadata.json");
        if metadata_path.exists() {
            let data = tokio::fs::read_to_string(&metadata_path).await?;
            let images: HashMap<String, ImageInfo> = serde_json::from_str(&data)?;
            *self.images.write().await = images;
        }
        Ok(())
    }

    /// Save image metadata to cache
    async fn save_image_metadata(&self) -> Result<(), AndroidPlatformError> {
        let metadata_path = self.cache_dir.join("metadata.json");
        let data = serde_json::to_string_pretty(&*self.images.read().await)?;
        tokio::fs::write(&metadata_path, data).await?;
        Ok(())
    }

    /// Pull image from registry
    pub async fn pull_image(
        &self,
        name: &str,
        tag: &str,
    ) -> Result<ImageInfo, AndroidPlatformError> {
        let image_name = format!("{}:{}", name, tag);

        info!("Pulling image: {}", image_name);

        // Try to pull from Docker registry first
        let output = tokio::process::Command::new("docker")
            .args(["pull", &image_name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            // Try with crane or skopeo as fallback
            return self.pull_with_crane(name, tag).await;
        }

        // Get image info
        let image_info = self.inspect_image(&image_name).await?;

        // Save metadata
        self.images
            .write()
            .await
            .insert(image_name.clone(), image_info.clone());
        self.save_image_metadata().await?;

        Ok(image_info)
    }

    /// Pull image with crane
    async fn pull_with_crane(
        &self,
        name: &str,
        tag: &str,
    ) -> Result<ImageInfo, AndroidPlatformError> {
        let image_name = format!("{}:{}", name, tag);

        let output = tokio::process::Command::new("crane")
            .args([
                "pull",
                &format!("{}:{}", name, tag),
                &format!("{}:{}", name, tag),
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::ConfigError(format!(
                "Crane pull failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        self.inspect_image(&format!("{}:{}", name, tag)).await
    }

    /// Inspect image
    pub async fn inspect_image(&self, image_name: &str) -> Result<ImageInfo, AndroidPlatformError> {
        let output = tokio::process::Command::new("docker")
            .args(["inspect", image_name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            return Err(AndroidPlatformError::ConfigError(format!(
                "docker inspect failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        let output_str = String::from_utf8_lossy(&output.stdout);
        let mut images: Vec<serde_json::Value> = serde_json::from_str(&output_str)?;

        if let Some(img) = images.first() {
            let image_info = ImageInfo {
                id: img["Id"].as_str().unwrap_or("").to_string(),
                name: img["RepoTags"]
                    .as_array()
                    .and_then(|tags| tags.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string(),
                tag: img["RepoTags"]
                    .as_array()
                    .and_then(|tags| tags.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or("latest")
                    .to_string(),
                digest: img["RepoDigests"]
                    .as_array()
                    .and_then(|tags| tags.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                size_bytes: img["Size"].as_u64().unwrap_or(0),
                created_at: SystemTime::now(),
                architecture: self
                    .detect_architecture(&img)
                    .await
                    .unwrap_or(Architecture::X86_64),
                os: img["Os"].as_str().unwrap_or("linux").to_string(),
                layers: self.extract_layers(&img).await.unwrap_or_default(),
            };

            return Ok(image_info);
        }

        Err(AndroidPlatformError::ConfigError(
            "No image found".to_string(),
        ))
    }

    async fn detect_architecture(
        &self,
        img: &serde_json::Value,
    ) -> Result<Architecture, AndroidPlatformError> {
        if let Some(arch) = img["Architecture"].as_str() {
            match arch {
                "amd64" | "x86_64" => Ok(Architecture::X86_64),
                "arm64" | "aarch64" => Ok(Architecture::Arm64),
                "arm" => Ok(Architecture::ArmV7),
                "386" => Ok(Architecture::X86),
                _ => Ok(Architecture::X86_64),
            }
        } else {
            Ok(Architecture::X86_64)
        }
    }

    async fn extract_layers(
        &self,
        img: &serde_json::Value,
    ) -> Result<Vec<LayerInfo>, AndroidPlatformError> {
        let mut layer_infos = Vec::new();

        if let Some(json_layers) = img["RootFS"]
            .as_object()
            .and_then(|r| r["Layers"].as_array())
        {
            for layer in json_layers {
                if let Some(diff_id) = layer["DiffID"].as_str() {
                    layer_infos.push(LayerInfo {
                        id: diff_id.to_string(),
                        size_bytes: 0, // Would need to query layer size
                        command: String::new(),
                        created_at: SystemTime::now(),
                    });
                }
            }
        }

        Ok(layer_infos)
    }

    /// Build image from Dockerfile
    pub async fn build_image(
        &self,
        dockerfile: &PathBuf,
        tag: String,
    ) -> Result<ImageInfo, AndroidPlatformError> {
        info!("Building image: {}", tag);

        let output = tokio::process::Command::new("docker")
            .args(["build", "-t", &tag, "-f", dockerfile.to_str().unwrap(), "."])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::ConfigError(format!(
                "Docker build failed: {}",
                stderr
            )));
        }

        self.inspect_image(&tag).await
    }

    /// Push image to registry
    pub async fn push_image(&self, name: &str, tag: &str) -> Result<(), AndroidPlatformError> {
        let image_name = format!("{}:{}", name, tag);

        let output = tokio::process::Command::new("docker")
            .args(["push", &image_name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::ConfigError(format!(
                "Docker push failed: {}",
                stderr
            )));
        }

        Ok(())
    }

    /// Remove image
    pub async fn remove_image(&self, name: &str) -> Result<(), AndroidPlatformError> {
        let output = tokio::process::Command::new("docker")
            .args(["rmi", name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::ConfigError(format!(
                "Docker rmi failed: {}",
                stderr
            )));
        }

        self.images.write().await.remove(name);
        self.save_image_metadata().await?;

        Ok(())
    }

    /// List images
    pub async fn list_images(&self) -> Vec<ImageInfo> {
        self.images.read().await.values().cloned().collect()
    }

    /// Get image info
    pub async fn get_image(&self, name: &str) -> Option<ImageInfo> {
        self.images.read().await.get(name).cloned()
    }

    /// List all images
    pub async fn list(&self) -> Vec<ImageInfo> {
        self.images.read().await.values().cloned().collect()
    }

    /// Pull image from registry
    pub async fn pull(&self, name: &str, tag: &str) -> Result<ImageInfo, AndroidPlatformError> {
        self.pull_image(name, tag).await
    }

    /// Prune unused images
    pub async fn prune_images(&self, keep_last: u32) -> Result<u64, AndroidPlatformError> {
        let output = tokio::process::Command::new("docker")
            .args([
                "image",
                "prune",
                "-a",
                "--filter",
                &format!("until={}h", 24 * keep_last),
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::ConfigError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::ConfigError(format!(
                "Docker image prune failed: {}",
                stderr
            )));
        }

        // Parse output for reclaimed space
        let output_str = String::from_utf8_lossy(&output.stdout);
        let reclaimed = output_str
            .lines()
            .find(|l| l.contains("reclaimed"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        self.load_image_metadata().await?;
        Ok(reclaimed)
    }
}

impl Default for ImageManager {
    fn default() -> Self {
        Self {
            config: AndroidPlatformConfig::default(),
            images: Arc::new(RwLock::new(HashMap::new())),
            cache_dir: PathBuf::from("/var/cache/mai/images"),
            running: Arc::new(AtomicBool::new(false)),
        }
    }
}
