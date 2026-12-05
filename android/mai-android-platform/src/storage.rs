//! Storage management for Android containers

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

use super::{
    AndroidPlatformConfig, AndroidPlatformError, StorageConfig, StorageDriver, StoragePool,
    VolumeConfig,
};

/// Storage manager for Android containers
pub struct StorageManager {
    config: AndroidPlatformConfig,
    volumes: Arc<RwLock<HashMap<String, VolumeConfig>>>,
    pools: Arc<RwLock<HashMap<String, StoragePool>>>,
    running: Arc<std::sync::atomic::AtomicBool>,
}

impl StorageManager {
    pub fn new(config: &AndroidPlatformConfig) -> Result<Self, AndroidPlatformError> {
        Ok(Self {
            config: config.clone(),
            volumes: Arc::new(RwLock::new(HashMap::new())),
            pools: Arc::new(RwLock::new(HashMap::new())),
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    pub async fn initialize(&self) -> Result<(), AndroidPlatformError> {
        info!("Initializing Storage Manager");

        // Create base storage directories
        tokio::fs::create_dir_all("/var/lib/lxc").await?;
        tokio::fs::create_dir_all("/var/lib/mai/volumes").await?;
        tokio::fs::create_dir_all("/var/lib/mai/images").await?;

        // Create default storage pool
        self.create_pool(
            "default",
            self.config.storage_driver,
            self.config.storage_gb,
        )
        .await?;

        self.running.store(true, Ordering::Relaxed);
        info!("Storage Manager initialized");
        Ok(())
    }

    /// Create a storage pool
    pub async fn create_pool(
        &self,
        name: &str,
        driver: StorageDriver,
        size_gb: u64,
    ) -> Result<(), AndroidPlatformError> {
        let pool = StoragePool {
            name: name.to_string(),
            driver,
            total_size_gb: size_gb,
            used_gb: 0,
            path: PathBuf::from(format!("/var/lib/mai/pools/{}", name)),
            volumes: Vec::new(),
        };

        tokio::fs::create_dir_all(&pool.path).await?;

        match driver {
            StorageDriver::Overlayfs => {
                // OverlayFS doesn't need special setup
            }
            StorageDriver::Btrfs => {
                self.create_btrfs_pool(&pool.path, size_gb).await?;
            }
            StorageDriver::Zfs => {
                self.create_zfs_pool(&pool.path, size_gb).await?;
            }
            StorageDriver::Lvm => {
                self.create_lvm_pool(&pool.path, size_gb).await?;
            }
            _ => {
                return Err(AndroidPlatformError::StorageSetupFailed(format!(
                    "Unsupported storage driver: {:?}",
                    driver
                )));
            }
        }

        self.pools.write().await.insert(name.to_string(), pool);
        Ok(())
    }

    /// Create Btrfs pool
    async fn create_btrfs_pool(
        &self,
        path: &PathBuf,
        size_gb: u64,
    ) -> Result<(), AndroidPlatformError> {
        // Create BTRFS filesystem
        let output = tokio::process::Command::new("mkfs.btrfs")
            .args(["-f", "-L", "mai-pool", path.to_str().unwrap()])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        // Create subvolume for containers
        let output = tokio::process::Command::new("btrfs")
            .args([
                "subvolume",
                "create",
                &path.join("containers").to_string_lossy(),
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        Ok(())
    }

    /// Create ZFS pool
    async fn create_zfs_pool(
        &self,
        path: &PathBuf,
        size_gb: u64,
    ) -> Result<(), AndroidPlatformError> {
        // Create ZFS dataset
        let dataset = format!("mai/pool/{}", path.file_name().unwrap().to_string_lossy());

        let output = tokio::process::Command::new("zfs")
            .args(["create", "-V", &format!("{}G", size_gb), &dataset])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        // Set compression
        let dataset_name = format!("mai/containers");
        let _ = tokio::process::Command::new("zfs")
            .args(["set", "compression=lz4", &dataset])
            .output()
            .await;

        Ok(())
    }

    /// Create LVM pool
    async fn create_lvm_pool(
        &self,
        path: &PathBuf,
        size_gb: u64,
    ) -> Result<(), AndroidPlatformError> {
        // Create logical volume
        let vg_name = "mai_vg";
        let lv_name = "containers";

        // Check if VG exists
        let output = tokio::process::Command::new("vgs")
            .args([vg_name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            // Create VG
            let output = tokio::process::Command::new("vgcreate")
                .args([vg_name, &path.to_string_lossy()])
                .output()
                .await
                .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(AndroidPlatformError::StorageError(stderr.to_string()));
            }
        }

        // Create LV
        let output = tokio::process::Command::new("lvcreate")
            .args(["-L", &format!("{}G", size_gb), "-n", lv_name, vg_name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        // Format with ext4
        let output = tokio::process::Command::new("mkfs.ext4")
            .args(["-F", &format!("/dev/{}/{}", vg_name, lv_name)])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        Ok(())
    }

    /// Create container storage
    pub async fn create_container_storage(
        &self,
        container_id: &str,
    ) -> Result<StorageConfig, AndroidPlatformError> {
        let pool = self
            .pools
            .read()
            .await
            .get("default")
            .ok_or(AndroidPlatformError::StorageSetupFailed(
                "Default pool not found".to_string(),
            ))?
            .clone();

        let volume_name = format!("{}-root", container_id);
        let volume = VolumeConfig {
            name: volume_name.clone(),
            driver: self.config.storage_driver,
            size_gb: self.config.storage_gb,
            path: self
                .pools
                .read()
                .await
                .get("default")
                .unwrap()
                .path
                .join(&volume_name),
            mount_point: PathBuf::from(format!("/var/lib/lxc/{}/rootfs", container_id)),
            options: HashMap::new(),
        };

        // Create volume
        match self.config.storage_driver {
            StorageDriver::Overlayfs => {
                self.create_overlay_volume(&volume).await?;
            }
            StorageDriver::Btrfs => {
                self.create_btrfs_subvolume(&volume).await?;
            }
            StorageDriver::Zfs => {
                self.create_zfs_dataset(&volume).await?;
            }
            StorageDriver::Lvm => {
                self.create_lvm_volume(&volume).await?;
            }
            _ => {
                return Err(AndroidPlatformError::StorageSetupFailed(format!(
                    "Unsupported storage driver: {:?}",
                    self.config.storage_driver
                )));
            }
        }

        let volume_path = volume.path.clone();

        self.volumes.write().await.insert(volume_name, volume);

        let config = StorageConfig {
            driver: self.config.storage_driver,
            size_gb: self.config.storage_gb,
            path: volume_path,
            read_only: false,
            options: HashMap::new(),
        };

        Ok(config)
    }

    /// Create overlayfs volume
    async fn create_overlay_volume(
        &self,
        volume: &VolumeConfig,
    ) -> Result<(), AndroidPlatformError> {
        let upper = volume.path.join("upper");
        let work = volume.path.join("work");
        let merged = volume.path.join("merged");

        tokio::fs::create_dir_all(&upper).await?;
        tokio::fs::create_dir_all(&work).await?;
        tokio::fs::create_dir_all(&merged).await?;

        Ok(())
    }

    /// Create Btrfs subvolume
    async fn create_btrfs_subvolume(
        &self,
        volume: &VolumeConfig,
    ) -> Result<(), AndroidPlatformError> {
        let output = tokio::process::Command::new("btrfs")
            .args(["subvolume", "create", volume.path.to_str().unwrap()])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        // Set quota
        let output = tokio::process::Command::new("btrfs")
            .args([
                "qgroup",
                "limit",
                &format!("{}G", volume.size_gb),
                volume.path.to_str().unwrap(),
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            warn!(
                "Failed to set quota: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    /// Create ZFS dataset
    async fn create_zfs_dataset(&self, volume: &VolumeConfig) -> Result<(), AndroidPlatformError> {
        let dataset = format!("mai/containers/{}", volume.name);

        let output = tokio::process::Command::new("zfs")
            .args([
                "create",
                "-p",
                &format!("-o quota={}G", volume.size_gb),
                &dataset,
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        // Set compression
        let dataset_name = format!("mai/containers/{}", volume.name);
        let _ = tokio::process::Command::new("zfs")
            .args(["set", "compression=lz4", &dataset_name])
            .output()
            .await;

        Ok(())
    }

    /// Create LVM volume
    async fn create_lvm_volume(&self, volume: &VolumeConfig) -> Result<(), AndroidPlatformError> {
        let vg_name = "mai_vg";
        let lv_name = &volume.name;

        // Check if VG exists
        let output = tokio::process::Command::new("vgs")
            .args([vg_name])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            // Create VG - would need a physical device
            return Err(AndroidPlatformError::StorageSetupFailed(
                "LVM volume group not found and no block device available".to_string(),
            ));
        }

        // Create LV
        let output = tokio::process::Command::new("lvcreate")
            .args([
                "-L",
                &format!("{}G", volume.size_gb),
                "-n",
                lv_name,
                vg_name,
            ])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        // Format with ext4
        let lv_path = format!("/dev/{}/{}", vg_name, lv_name);
        let output = tokio::process::Command::new("mkfs.ext4")
            .args(["-F", "-L", &format!("mai-{}", volume.name), &lv_path])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AndroidPlatformError::StorageError(stderr.to_string()));
        }

        Ok(())
    }

    /// Mount container storage
    pub async fn mount_container_storage(
        &self,
        container_id: &str,
    ) -> Result<(), AndroidPlatformError> {
        let volumes = self.volumes.read().await;
        let volume_name = format!("{}-root", container_id);

        let volume = volumes
            .get(&volume_name)
            .ok_or(AndroidPlatformError::StorageSetupFailed(format!(
                "Volume not found for container {}",
                container_id
            )))?
            .clone();

        let mount_point = PathBuf::from(format!("/var/lib/lxc/{}/rootfs", container_id));
        tokio::fs::create_dir_all(&mount_point).await?;

        match volume.driver {
            StorageDriver::Overlayfs => {
                // For overlayfs, we mount the merged directory
                let merged = volume.path.join("merged");
                let mount_point_str = mount_point.display().to_string();
                let output = tokio::process::Command::new("mount")
                    .args([
                        "-t",
                        "overlay",
                        "overlay",
                        "-o",
                        &format!(
                            "lowerdir={},upperdir={},workdir={}",
                            volume.path.join("lower").display(),
                            volume.path.join("upper").display(),
                            volume.path.join("work").display()
                        ),
                        &mount_point_str,
                    ])
                    .output()
                    .await
                    .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    return Err(AndroidPlatformError::StorageError(stderr.to_string()));
                }
            }
            StorageDriver::Btrfs => {
                let output = tokio::process::Command::new("mount")
                    .args([
                        "-t",
                        "btrfs",
                        "-o",
                        "subvol=@",
                        volume.path.to_str().unwrap(),
                        &mount_point.display().to_string(),
                    ])
                    .output()
                    .await
                    .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    return Err(AndroidPlatformError::StorageError(stderr.to_string()));
                }
            }
            StorageDriver::Zfs => {
                let dataset = format!("mai/containers/{}", container_id);
                let output = tokio::process::Command::new("zfs")
                    .args(["mount", &format!("{}/{}", dataset, volume.name)])
                    .output()
                    .await
                    .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    return Err(AndroidPlatformError::StorageError(stderr.to_string()));
                }
            }
            StorageDriver::Lvm => {
                let lv_path = format!("/dev/mai_vg/{}", volume.name);
                let output = tokio::process::Command::new("mount")
                    .args(["-t", "ext4", &lv_path, &mount_point.display().to_string()])
                    .output()
                    .await
                    .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    return Err(AndroidPlatformError::StorageError(stderr.to_string()));
                }
            }
            _ => {
                return Err(AndroidPlatformError::StorageSetupFailed(format!(
                    "Unsupported storage driver: {:?}",
                    volume.driver
                )));
            }
        }

        Ok(())
    }

    /// Unmount container storage
    pub async fn unmount_container_storage(
        &self,
        container_id: &str,
    ) -> Result<(), AndroidPlatformError> {
        let mount_point = PathBuf::from(format!("/var/lib/lxc/{}/rootfs", container_id));

        let output = tokio::process::Command::new("umount")
            .args([mount_point.to_str().unwrap()])
            .output()
            .await
            .map_err(|e| AndroidPlatformError::StorageError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // Might already be unmounted
            warn!("Unmount warning: {}", stderr);
        }

        Ok(())
    }

    /// Delete container storage
    pub async fn delete_container_storage(
        &self,
        container_id: &str,
    ) -> Result<(), AndroidPlatformError> {
        let volume_name = format!("{}-root", container_id);

        // Unmount first
        let _ = self.unmount_container_storage(container_id).await;

        // Remove volume
        self.volumes.write().await.remove(&volume_name);

        // Remove from pool
        if let Some(pool) = self.pools.write().await.get_mut("default") {
            pool.volumes.retain(|v| v != &volume_name);
        }

        // Remove volume files
        let volume_path = PathBuf::from(format!("/var/lib/mai/pools/default/{}", volume_name));
        if volume_path.exists() {
            tokio::fs::remove_dir_all(&volume_path).await?;
        }

        Ok(())
    }

    /// Get volume info
    pub async fn get_volume_info(&self, name: &str) -> Option<VolumeConfig> {
        self.volumes.read().await.get(name).cloned()
    }

    /// List all volumes
    pub async fn list_volumes(&self) -> Vec<VolumeConfig> {
        self.volumes.read().await.values().cloned().collect()
    }

    /// Get pool info
    pub async fn get_pool_info(&self, name: &str) -> Option<StoragePool> {
        self.pools.read().await.get(name).cloned()
    }

    /// List all pools
    pub async fn list_pools(&self) -> Vec<StoragePool> {
        self.pools.read().await.values().cloned().collect()
    }
}
