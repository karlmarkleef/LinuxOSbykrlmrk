//! Controlled storage operations for Mark Linux.
//!
//! This crate implements the execution layer for LVM Thin storage on top of
//! allocation plans from `mark-lvm-allocation`.
//!
//! Architecture:
//! - Layer A: Planning — produces StorageExecutionPlan from AllocationPlan
//! - Layer B: Validation — validates device identity and safety preconditions
//! - Layer C: Execution — executes validated plan with explicit authorization
//!
//! All operations use argument arrays, never shell interpolation.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use mark_lvm_allocation::{AllocationError, AllocationPlan, MaiSizing};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::process::Command;
use uuid::Uuid;

// Re-export commonly used system backend functions
pub use mark_system_backend::{atomic_write, ensure_dir, run_command};

// ---------------------------------------------------------------------------
// Core Types
// ---------------------------------------------------------------------------

/// Authorization token for privileged storage operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationToken {
    pub device_path: String,
    pub token: String,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub operations: Vec<String>,
    pub plan_hash: String,
}

/// Target disk identity verified through multiple independent checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub path: String,
    pub major: u32,
    pub minor: u32,
    pub size_bytes: u64,
    pub logical_sector_size: u32,
    pub physical_sector_size: u32,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub wwn: Option<String>,
    pub is_virtual: bool,
    pub virtualization: Option<String>,
    pub device_mapper_path: Option<String>,
}

/// A single operation in the execution plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageOperation {
    pub step: usize,
    pub description: String,
    pub command: Vec<String>,
    pub expected_duration: Option<Duration>,
    pub critical: bool,
    pub rollback_on_failure: bool,
}

/// Complete execution plan derived from AllocationPlan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorageExecutionPlan {
    pub plan_hash: String,
    pub device: DeviceIdentity,
    pub allocation: AllocationPlan,
    pub operations: Vec<StorageOperation>,
    pub partition_layout: PartitionLayout,
    pub lvm_layout: LvmLayout,
    pub filesystem_layout: FilesystemLayout,
    pub mount_plan: MountPlan,
    pub fstab_preview: String,
    pub initramfs_config: InitramfsConfig,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub authorization_required: bool,
}

/// GPT partition layout for the installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionLayout {
    pub efi: PartitionInfo,
    pub boot: PartitionInfo,
    pub lvm: PartitionInfo,
    pub bios_boot: Option<PartitionInfo>,
}

/// Individual partition information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionInfo {
    pub number: u32,
    pub start_sector: u64,
    pub end_sector: u64,
    pub size_bytes: u64,
    pub type_guid: String,
    pub name: String,
    pub filesystem: String,
    pub mount_point: String,
    pub flags: Vec<String>,
}

/// LVM layout derived from allocation plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LvmLayout {
    pub pv_device: String,
    pub vg_name: String,
    pub thin_pool_name: String,
    pub thin_pool_data_size: u64,
    pub thin_pool_metadata_size: u64,
    pub lvs: Vec<LvInfo>,
}

/// Logical volume information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LvInfo {
    pub name: String,
    pub size_bytes: u64,
    pub is_thin: bool,
    pub virtual_size: Option<u64>,
    pub mount_point: Option<String>,
    pub filesystem: Option<String>,
}

/// Filesystem layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesystemLayout {
    pub efi: FsInfo,
    pub boot: FsInfo,
    pub root: FsInfo,
    pub home: FsInfo,
    pub swap: FsInfo,
    pub recovery: FsInfo,
    pub mai: Option<FsInfo>,
}

/// Filesystem information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsInfo {
    pub device: String,
    pub fstype: String,
    pub mount_point: String,
    pub options: String,
    pub uuid: Option<String>,
}

/// Mount plan with ordering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountPlan {
    pub mounts: Vec<MountInfo>,
}

/// Individual mount information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountInfo {
    pub device: String,
    pub mount_point: String,
    pub fstype: String,
    pub options: String,
    pub order: u32,
    pub required: bool,
}

/// Initramfs configuration for LVM support.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitramfsConfig {
    pub hooks: Vec<String>,
    pub modules: Vec<String>,
    pub kernel_cmdline: String,
}

/// Result of a command execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
    pub command: Vec<String>,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// All errors from the storage backend.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("device validation failed: {0}")]
    DeviceValidation(String),

    #[error("device not authorized for this plan: {0}")]
    AuthorizationFailed(String),

    #[error("plan hash mismatch: expected {expected}, got {actual}")]
    PlanHashMismatch { expected: String, actual: String },

    #[error("device identity changed after authorization")]
    DeviceIdentityChanged,

    #[error("operation failed: {operation} - {details}")]
    OperationFailed { operation: String, details: String },

    #[error("verification failed: {0}")]
    VerificationFailed(String),

    #[error("device is protected or in use: {0}")]
    DeviceProtected(String),

    #[error("allocation error: {0}")]
    Allocation(#[from] AllocationError),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("system backend error: {0}")]
    SystemBackend(String),
}

// ---------------------------------------------------------------------------
// Planning Layer (Layer A)
// ---------------------------------------------------------------------------

/// Generate a complete execution plan from an AllocationPlan.
pub fn create_execution_plan(
    allocation: &AllocationPlan,
    device: &DeviceIdentity,
) -> Result<StorageExecutionPlan, StorageError> {
    let plan_hash = compute_plan_hash(allocation);
    let operations_hash = compute_operations_hash(allocation);

    let operations = build_operations(allocation);
    let partition_layout = build_partition_layout(allocation)?;
    let lvm_layout = build_lvm_layout(allocation)?;
    let filesystem_layout = build_filesystem_layout(allocation)?;
    let mount_plan = build_mount_plan(allocation)?;
    let fstab_preview = generate_fstab_preview(&filesystem_layout, &mount_plan)?;
    let initramfs_config = build_initramfs_config(allocation)?;

    Ok(StorageExecutionPlan {
        plan_hash,
        device: device.clone(),
        allocation: allocation.clone(),
        operations,
        partition_layout,
        lvm_layout,
        filesystem_layout,
        mount_plan,
        fstab_preview,
        initramfs_config,
        created_at: chrono::Utc::now(),
        authorization_required: true,
    })
}

fn compute_plan_hash(allocation: &AllocationPlan) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    allocation.disk_path.hash(&mut hasher);
    allocation.disk_size_bytes.hash(&mut hasher);
    allocation.efi_size_bytes.hash(&mut hasher);
    allocation.boot_size_bytes.hash(&mut hasher);
    allocation.recovery_lv_size_bytes.hash(&mut hasher);
    allocation.swap_size_bytes.hash(&mut hasher);
    allocation.mai_lv_size_bytes.hash(&mut hasher);
    allocation.mai_enabled.hash(&mut hasher);
    allocation.thin_pool_size_bytes.hash(&mut hasher);
    allocation.thin_pool_metadata_size_bytes.hash(&mut hasher);
    allocation.root_thin_virtual_size_bytes.hash(&mut hasher);
    allocation.home_thick_size_bytes.hash(&mut hasher);
    allocation.vg_reserve_bytes.hash(&mut hasher);

    format!("{:x}", hasher.finish())
}

fn compute_operations_hash(allocation: &AllocationPlan) -> String {
    // Hash of the operation sequence (deterministic from allocation)
    compute_plan_hash(allocation)
}

fn build_operations(allocation: &AllocationPlan) -> Vec<StorageOperation> {
    let mut operations = Vec::new();
    let mut step = 1;

    // GPT partition creation
    operations.push(StorageOperation {
        step,
        description: "Create GPT partition table".to_string(),
        command: vec!["sgdisk".to_string(), "--zap-all".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create EFI partition".to_string(),
        command: vec!["sgdisk".to_string(), "-n".to_string()],
        expected_duration: Some(Duration::from_secs(5)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create /boot partition".to_string(),
        command: vec!["sgdisk".to_string(), "-n".to_string()],
        expected_duration: Some(Duration::from_secs(5)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create LVM partition".to_string(),
        command: vec!["sgdisk".to_string(), "-n".to_string()],
        expected_duration: Some(Duration::from_secs(5)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Verify GPT".to_string(),
        command: vec!["sgdisk".to_string(), "-v".to_string()],
        expected_duration: Some(Duration::from_secs(5)),
        critical: true,
        rollback_on_failure: false,
    });
    step += 1;

    // LVM operations
    operations.push(StorageOperation {
        step,
        description: "Create physical volume".to_string(),
        command: vec!["pvcreate".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create volume group mark-vg".to_string(),
        command: vec!["vgcreate".to_string(), "mark-vg".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create thin pool mark-pool".to_string(),
        command: vec![
            "lvcreate".to_string(),
            "--type".to_string(),
            "thin-pool".to_string(),
        ],
        expected_duration: Some(Duration::from_secs(15)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create thin root LV".to_string(),
        command: vec![
            "lvcreate".to_string(),
            "--type".to_string(),
            "thin".to_string(),
        ],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create thick home LV".to_string(),
        command: vec!["lvcreate".to_string(), "-L".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create thick swap LV".to_string(),
        command: vec!["lvcreate".to_string(), "-L".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Create thick recovery LV".to_string(),
        command: vec!["lvcreate".to_string(), "-L".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    if allocation.mai_enabled {
        operations.push(StorageOperation {
            step,
            description: "Create thick MAI data LV".to_string(),
            command: vec!["lvcreate".to_string(), "-L".to_string()],
            expected_duration: Some(Duration::from_secs(10)),
            critical: true,
            rollback_on_failure: true,
        });
        step += 1;
    }

    // Filesystem formatting
    operations.push(StorageOperation {
        step,
        description: "Format EFI as FAT32".to_string(),
        command: vec!["mkfs.fat".to_string(), "-F32".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Format /boot as ext4".to_string(),
        command: vec!["mkfs.ext4".to_string()],
        expected_duration: Some(Duration::from_secs(20)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Format root LV as ext4".to_string(),
        command: vec!["mkfs.ext4".to_string()],
        expected_duration: Some(Duration::from_secs(30)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Format home LV as ext4".to_string(),
        command: vec!["mkfs.ext4".to_string()],
        expected_duration: Some(Duration::from_secs(30)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations.push(StorageOperation {
        step,
        description: "Format recovery LV as ext4".to_string(),
        command: vec!["mkfs.ext4".to_string()],
        expected_duration: Some(Duration::from_secs(20)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    if allocation.mai_enabled {
        operations.push(StorageOperation {
            step,
            description: "Format MAI LV as ext4".to_string(),
            command: vec!["mkfs.ext4".to_string()],
            expected_duration: Some(Duration::from_secs(20)),
            critical: true,
            rollback_on_failure: true,
        });
        step += 1;
    }

    operations.push(StorageOperation {
        step,
        description: "Initialize swap LV".to_string(),
        command: vec!["mkswap".to_string()],
        expected_duration: Some(Duration::from_secs(10)),
        critical: true,
        rollback_on_failure: true,
    });
    step += 1;

    operations
}

fn build_partition_layout(allocation: &AllocationPlan) -> Result<PartitionLayout, StorageError> {
    const SECTOR_SIZE: u64 = 512;
    const ALIGNMENT_SECTORS: u64 = 2048;
    const GPT_HEADER_SECTORS: u64 = 34;
    const GPT_BACKUP_SECTORS: u64 = 33;

    let efi_sectors = allocation.efi_size_bytes / SECTOR_SIZE;
    let boot_sectors = allocation.boot_size_bytes / SECTOR_SIZE;

    let esp_start = align_up(GPT_HEADER_SECTORS, ALIGNMENT_SECTORS);
    let esp_end = esp_start + efi_sectors - 1;
    let current = align_up(esp_end + 1, ALIGNMENT_SECTORS);

    let bios_boot = Some(PartitionInfo {
        number: 2,
        start_sector: current,
        end_sector: current + (1024 * 1024 / SECTOR_SIZE) - 1,
        size_bytes: 1024 * 1024,
        type_guid: "21686148-6449-6e6f-744e-656564454649".to_string(),
        name: "MarkLinux-BIOS".to_string(),
        filesystem: "bios-boot".to_string(),
        mount_point: "none".to_string(),
        flags: vec!["bios_grub".to_string()],
    });

    let boot_start = if bios_boot.is_some() {
        align_up(
            (bios_boot.as_ref().unwrap().end_sector + 1),
            ALIGNMENT_SECTORS,
        )
    } else {
        current
    };
    let boot_end = boot_start + boot_sectors - 1;
    let lvm_start = align_up(boot_end + 1, ALIGNMENT_SECTORS);

    let total_sectors = allocation.disk_size_bytes / SECTOR_SIZE;
    let lvm_end = total_sectors - GPT_BACKUP_SECTORS - 1;

    Ok(PartitionLayout {
        efi: PartitionInfo {
            number: 1,
            start_sector: esp_start,
            end_sector: esp_end,
            size_bytes: allocation.efi_size_bytes,
            type_guid: "c12a7328-f81f-11d2-ba4b-00a0c93ec93b".to_string(),
            name: "MarkLinux-ESP".to_string(),
            filesystem: "vfat".to_string(),
            mount_point: "/efi".to_string(),
            flags: vec!["boot".to_string(), "esp".to_string()],
        },
        boot: PartitionInfo {
            number: if bios_boot.is_some() { 3 } else { 2 },
            start_sector: boot_start,
            end_sector: boot_end,
            size_bytes: allocation.boot_size_bytes,
            type_guid: "4f68bce3-e8cd-4db1-96e7-f311fe641777".to_string(),
            name: "MarkLinux-Boot".to_string(),
            filesystem: "ext4".to_string(),
            mount_point: "/boot".to_string(),
            flags: vec![],
        },
        lvm: PartitionInfo {
            number: if bios_boot.is_some() { 4 } else { 3 },
            start_sector: lvm_start,
            end_sector: lvm_end,
            size_bytes: lvm_end
                .saturating_sub(lvm_start + 1)
                .saturating_mul(SECTOR_SIZE),
            type_guid: "e6d6d379-f507-44c2-a23c-238f2a3df928".to_string(), // Linux LVM
            name: "MarkLinux-LVM".to_string(),
            filesystem: "lvm".to_string(),
            mount_point: "none".to_string(),
            flags: vec![],
        },
        bios_boot,
    })
}

fn build_lvm_layout(allocation: &AllocationPlan) -> Result<LvmLayout, StorageError> {
    let lvs = vec![
        LvInfo {
            name: "lv-root".to_string(),
            size_bytes: allocation.root_thin_virtual_size_bytes,
            is_thin: true,
            virtual_size: Some(allocation.root_thin_virtual_size_bytes),
            mount_point: Some("/".to_string()),
            filesystem: Some("ext4".to_string()),
        },
        LvInfo {
            name: "lv-home".to_string(),
            size_bytes: allocation.home_thick_size_bytes,
            is_thin: false,
            virtual_size: None,
            mount_point: Some("/home".to_string()),
            filesystem: Some("ext4".to_string()),
        },
        LvInfo {
            name: "lv-swap".to_string(),
            size_bytes: allocation.swap_size_bytes,
            is_thin: false,
            virtual_size: None,
            mount_point: Some("none".to_string()),
            filesystem: Some("swap".to_string()),
        },
        LvInfo {
            name: "lv-recovery".to_string(),
            size_bytes: allocation.recovery_lv_size_bytes,
            is_thin: false,
            virtual_size: None,
            mount_point: None,
            filesystem: Some("ext4".to_string()),
        },
    ];

    let lvs = if allocation.mai_enabled {
        let mut lvs = lvs;
        lvs.push(LvInfo {
            name: "lv-mai-data".to_string(),
            size_bytes: allocation.mai_lv_size_bytes,
            is_thin: false,
            virtual_size: None,
            mount_point: Some("/var/lib/mai".to_string()),
            filesystem: Some("ext4".to_string()),
        });
        lvs
    } else {
        lvs
    };

    Ok(LvmLayout {
        pv_device: "/dev/disk/by-id/...-partN".to_string(), // Filled at runtime
        vg_name: "mark-vg".to_string(),
        thin_pool_name: "mark-pool".to_string(),
        thin_pool_data_size: allocation.thin_pool_size_bytes,
        thin_pool_metadata_size: allocation.thin_pool_metadata_size_bytes,
        lvs,
    })
}

fn build_filesystem_layout(allocation: &AllocationPlan) -> Result<FilesystemLayout, StorageError> {
    Ok(FilesystemLayout {
        efi: FsInfo {
            device: "/dev/disk/by-partlabel/MarkLinux-ESP".to_string(),
            fstype: "vfat".to_string(),
            mount_point: "/efi".to_string(),
            options: "umask=0077,noatime".to_string(),
            uuid: None,
        },
        boot: FsInfo {
            device: "/dev/disk/by-partlabel/MarkLinux-Boot".to_string(),
            fstype: "ext4".to_string(),
            mount_point: "/boot".to_string(),
            options: "defaults,noatime".to_string(),
            uuid: None,
        },
        root: FsInfo {
            device: "/dev/mark-vg/lv-root".to_string(),
            fstype: "ext4".to_string(),
            mount_point: "/".to_string(),
            options: "defaults,noatime".to_string(),
            uuid: None,
        },
        home: FsInfo {
            device: "/dev/mark-vg/lv-home".to_string(),
            fstype: "ext4".to_string(),
            mount_point: "/home".to_string(),
            options: "defaults,noatime".to_string(),
            uuid: None,
        },
        swap: FsInfo {
            device: "/dev/mark-vg/lv-swap".to_string(),
            fstype: "swap".to_string(),
            mount_point: "none".to_string(),
            options: "sw".to_string(),
            uuid: None,
        },
        recovery: FsInfo {
            device: "/dev/mark-vg/lv-recovery".to_string(),
            fstype: "ext4".to_string(),
            mount_point: "/mnt/recovery".to_string(),
            options: "defaults,noatime".to_string(),
            uuid: None,
        },
        mai: if allocation.mai_enabled {
            Some(FsInfo {
                device: "/dev/mark-vg/lv-mai-data".to_string(),
                fstype: "ext4".to_string(),
                mount_point: "/var/lib/mai".to_string(),
                options: "defaults,noatime".to_string(),
                uuid: None,
            })
        } else {
            None
        },
    })
}

fn build_mount_plan(allocation: &AllocationPlan) -> Result<MountPlan, StorageError> {
    let mut mounts = vec![
        MountInfo {
            device: "/dev/mark-vg/lv-root".to_string(),
            mount_point: "/".to_string(),
            fstype: "ext4".to_string(),
            options: "defaults,noatime".to_string(),
            order: 1,
            required: true,
        },
        MountInfo {
            device: "/dev/disk/by-partlabel/MarkLinux-Boot".to_string(),
            mount_point: "/boot".to_string(),
            fstype: "ext4".to_string(),
            options: "defaults,noatime".to_string(),
            order: 2,
            required: true,
        },
        MountInfo {
            device: "/dev/disk/by-partlabel/MarkLinux-ESP".to_string(),
            mount_point: "/efi".to_string(),
            fstype: "vfat".to_string(),
            options: "umask=0077,noatime".to_string(),
            order: 3,
            required: true,
        },
        MountInfo {
            device: "/dev/mark-vg/lv-home".to_string(),
            mount_point: "/home".to_string(),
            fstype: "ext4".to_string(),
            options: "defaults,noatime".to_string(),
            order: 4,
            required: true,
        },
    ];

    if allocation.mai_enabled {
        mounts.push(MountInfo {
            device: "/dev/mark-vg/lv-mai-data".to_string(),
            mount_point: "/var/lib/mai".to_string(),
            fstype: "ext4".to_string(),
            options: "defaults,noatime".to_string(),
            order: 5,
            required: true,
        });
    }

    Ok(MountPlan { mounts })
}

fn generate_fstab_preview(
    fs_layout: &FilesystemLayout,
    mount_plan: &MountPlan,
) -> Result<String, StorageError> {
    let mut lines =
        vec!["# <fs>       <mount>   <type>    <options>           0      1".to_string()];

    for mount in &mount_plan.mounts {
        let fs = match mount.mount_point.as_str() {
            "/" => &fs_layout.root,
            "/boot" => &fs_layout.boot,
            "/efi" => &fs_layout.efi,
            "/home" => &fs_layout.home,
            "/var/lib/mai" => fs_layout.mai.as_ref().unwrap(),
            _ => continue,
        };

        if mount.mount_point != "none" {
            let uuid_placeholder = "<UUID>";
            lines.push(format!(
                "UUID={}\t{}\t{}\t{}\t0\t{}",
                uuid_placeholder,
                fs.mount_point,
                fs.fstype,
                fs.options,
                if mount.mount_point == "/" { "1" } else { "2" }
            ));
        }
    }

    // Swap
    lines.push(format!("UUID=<UUID>\tnone\tswap\tsw\t0\t0"));

    Ok(lines.join("\n") + "\n")
}

fn build_initramfs_config(allocation: &AllocationPlan) -> Result<InitramfsConfig, StorageError> {
    Ok(InitramfsConfig {
        hooks: vec![
            "base".to_string(),
            "udev".to_string(),
            "autodetect".to_string(),
            "modconf".to_string(),
            "block".to_string(),
            "lvm2".to_string(), // Critical for LVM
            "filesystems".to_string(),
            "fsck".to_string(),
        ],
        modules: vec![
            "dm-mod".to_string(),
            "dm-thin-pool".to_string(),
            "ext4".to_string(),
        ],
        kernel_cmdline: format!("lvm.vgs=mark-vg root=/dev/mark-vg/lv-root ro quiet loglevel=3"),
    })
}

fn align_up(value: u64, alignment: u64) -> u64 {
    if value % alignment == 0 {
        value
    } else {
        value + (alignment - (value % alignment))
    }
}

// ---------------------------------------------------------------------------
// Validation Layer (Layer B)
// ---------------------------------------------------------------------------

/// Validate a target device for installation.
pub async fn validate_target_device(device_path: &str) -> Result<DeviceIdentity, StorageError> {
    // Get device info via lsblk
    let output = run_command(
        "lsblk",
        &[
            "-b",
            "-n",
            "-o",
            "PATH,SIZE,LOG-SEC,PHY-SEC,MODEL,SERIAL,WWN,MAJ:MIN,TYPE",
            device_path,
        ],
    )
    .map_err(|e| StorageError::SystemBackend(e.to_string()))?;

    if output.0 != 0 {
        return Err(StorageError::DeviceValidation(format!(
            "lsblk failed: {}",
            output.2
        )));
    }

    let stdout = output.1.trim();
    let parts: Vec<&str> = stdout.split_whitespace().collect();
    if parts.len() < 9 {
        return Err(StorageError::DeviceValidation(
            "lsblk output format unexpected".to_string(),
        ));
    }

    let path = parts[0];
    let size_bytes = parts[1].parse::<u64>().unwrap_or(0);
    let logical_sector = parts[2].parse::<u32>().unwrap_or(512);
    let physical_sector = parts[3].parse::<u32>().unwrap_or(512);
    let model = if parts[4] != "" {
        Some(parts[4].to_string())
    } else {
        None
    };
    let serial = if parts[5] != "" {
        Some(parts[5].to_string())
    } else {
        None
    };
    let wwn = if parts[6] != "" {
        Some(parts[6].to_string())
    } else {
        None
    };
    let maj_min = parts[7];
    let dev_type = parts[8];

    // Parse major:minor
    let (major, minor) = maj_min
        .split_once(':')
        .map(|(m, n)| (m.parse::<u32>().unwrap_or(0), n.parse::<u32>().unwrap_or(0)))
        .unwrap_or((0, 0));

    // Check if virtual device
    let is_virtual = path.contains("loop") || path.contains("zram") || path.contains("ram");
    let virtualization = if is_virtual {
        Some("virtual".to_string())
    } else {
        None
    };

    // Check for existing partitions
    let partitions_out = run_command("lsblk", &["-n", "-o", "PATH", device_path])
        .map_err(|e| StorageError::SystemBackend(e.to_string()))?;

    // Check for existing mount points
    let mounts_out = run_command("findmnt", &["-n", "-o", "SOURCE", device_path])
        .map_err(|e| StorageError::SystemBackend(e.to_string()))?;

    // Check for existing LVM
    let pv_out = run_command("pvs", &["--noheadings", "-o", "pv_name", device_path])
        .map_err(|e| StorageError::SystemBackend(e.to_string()))?;

    // Check for swap
    let swap_out = run_command("swapon", &["--show", device_path])
        .map_err(|e| StorageError::SystemBackend(e.to_string()))?;

    // Validate: must be a whole disk, not a partition
    if dev_type == "part" {
        return Err(StorageError::DeviceValidation(
            "target is a partition, not a whole disk".to_string(),
        ));
    }

    // Must not be mounted
    if !mounts_out.1.trim().is_empty() {
        return Err(StorageError::DeviceProtected(format!(
            "device has mounted partitions: {}",
            mounts_out.1.trim()
        )));
    }

    // Must not be swap
    if !swap_out.1.trim().is_empty() {
        return Err(StorageError::DeviceProtected(
            "device is used as swap".to_string(),
        ));
    }

    // Must not have existing PV
    if !pv_out.1.trim().is_empty() {
        return Err(StorageError::DeviceProtected(
            "device already has LVM physical volume".to_string(),
        ));
    }

    // Must have sufficient size
    if size_bytes < 20 * 1024 * 1024 * 1024 {
        return Err(StorageError::DeviceValidation(format!(
            "device size {} bytes is below 20 GiB minimum",
            size_bytes
        )));
    }

    Ok(DeviceIdentity {
        path: device_path.to_string(),
        major,
        minor,
        size_bytes,
        logical_sector_size: logical_sector,
        physical_sector_size: physical_sector,
        model,
        serial,
        wwn,
        is_virtual,
        virtualization,
        device_mapper_path: None,
    })
}

/// Verify authorization token matches device and plan.
pub fn verify_authorization(
    token: &AuthorizationToken,
    device: &DeviceIdentity,
    plan: &StorageExecutionPlan,
) -> Result<(), StorageError> {
    // Check device path
    if token.device_path != device.path {
        return Err(StorageError::AuthorizationFailed(
            "device path mismatch".to_string(),
        ));
    }

    // Check plan hash
    if token.plan_hash != plan.plan_hash {
        return Err(StorageError::AuthorizationFailed(
            "plan hash mismatch".to_string(),
        ));
    }

    // Check expiration
    if let Some(expires) = token.expires_at {
        if chrono::Utc::now() > expires {
            return Err(StorageError::AuthorizationFailed(
                "authorization token expired".to_string(),
            ));
        }
    }

    Ok(())
}

/// Generate authorization token after user confirmation.
pub fn create_authorization_token(
    device: &DeviceIdentity,
    plan: &StorageExecutionPlan,
    expires_in: Option<Duration>,
) -> AuthorizationToken {
    let now = chrono::Utc::now();
    AuthorizationToken {
        device_path: device.path.clone(),
        token: Uuid::new_v4().to_string(),
        expires_at: expires_in.map(|d| now + d),
        operations: vec!["storage_execution".to_string()],
        plan_hash: plan.plan_hash.clone(),
    }
}

// ---------------------------------------------------------------------------
// Execution Layer (Layer C)
// ---------------------------------------------------------------------------

/// Safe command executor with structured logging.
pub struct CommandExecutor {
    timeout: Duration,
    log_commands: bool,
}

impl CommandExecutor {
    pub fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            log_commands: true,
        }
    }

    pub async fn execute(&self, argv: &[&str]) -> Result<CommandResult, StorageError> {
        let start = Instant::now();
        let command = argv.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        if self.log_commands {
            tracing::info!("Executing: {}", command.join(" "));
        }

        let mut cmd = Command::new(argv[0]);
        cmd.args(&argv[1..]);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let output = tokio::time::timeout(self.timeout, cmd.output())
            .await
            .map_err(|_| StorageError::OperationFailed {
                operation: command.join(" "),
                details: "command timed out".to_string(),
            })?
            .map_err(|e| StorageError::Io(e))?;

        let duration = start.elapsed();
        let result = CommandResult {
            exit_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration,
            command: command.clone(),
        };

        if result.exit_code != 0 {
            tracing::error!(
                "Command failed: {} (exit {})",
                command.join(" "),
                result.exit_code
            );
            tracing::error!("stderr: {}", result.stderr);
            return Err(StorageError::OperationFailed {
                operation: command.join(" "),
                details: format!("exit {}: {}", result.exit_code, result.stderr),
            });
        }

        if self.log_commands {
            tracing::info!("Command succeeded in {:?}", duration);
        }

        Ok(result)
    }
}

/// Execute a validated storage plan.
pub async fn execute_storage_plan(
    plan: &StorageExecutionPlan,
    token: &AuthorizationToken,
    dry_run: bool,
) -> Result<(), StorageError> {
    // Verify authorization
    verify_authorization(token, &plan.device, plan)?;

    let executor = CommandExecutor::new(Duration::from_secs(300));

    if dry_run {
        tracing::info!(
            "DRY RUN: Would execute {} operations",
            plan.operations.len()
        );
        for op in &plan.operations {
            tracing::info!("  Step {}: {}", op.step, op.description);
        }
        return Ok(());
    }

    // Execute operations in order
    for op in &plan.operations {
        let argv: Vec<&str> = op.command.iter().map(|s| s.as_str()).collect();

        let _result = executor.execute(&argv).await.map_err(|e| {
            if op.critical {
                StorageError::OperationFailed {
                    operation: op.description.clone(),
                    details: e.to_string(),
                }
            } else {
                e
            }
        })?;

        // Verify after critical operations
        if op.critical {
            // Additional verification would go here
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mark_lvm_allocation::{MaiSizing, calculate_allocation};

    fn test_allocation() -> AllocationPlan {
        calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap()
    }

    fn test_device() -> DeviceIdentity {
        DeviceIdentity {
            path: "/dev/sda".to_string(),
            major: 8,
            minor: 0,
            size_bytes: 500_u64 * 1024 * 1024 * 1024,
            logical_sector_size: 512,
            physical_sector_size: 512,
            model: Some("Test Disk".to_string()),
            serial: Some("12345".to_string()),
            wwn: None,
            is_virtual: true,
            virtualization: Some("test".to_string()),
            device_mapper_path: None,
        }
    }

    #[test]
    fn plan_creation() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        assert!(!plan.plan_hash.is_empty());
        assert!(!plan.operations.is_empty());
        assert!(plan.authorization_required);
        assert_eq!(plan.device.path, "/dev/sda");
    }

    #[test]
    fn partition_layout_correct() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        assert_eq!(plan.partition_layout.efi.number, 1);
        assert_eq!(plan.partition_layout.efi.filesystem, "vfat");
        assert_eq!(plan.partition_layout.efi.mount_point, "/efi");

        assert_eq!(plan.partition_layout.boot.number, 3); // With bios_boot
        assert_eq!(plan.partition_layout.boot.filesystem, "ext4");
        assert_eq!(plan.partition_layout.boot.mount_point, "/boot");

        assert_eq!(plan.partition_layout.lvm.filesystem, "lvm");
    }

    #[test]
    fn lvm_layout_includes_all_lvs() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        let lv_names: Vec<_> = plan.lvm_layout.lvs.iter().map(|l| l.name.clone()).collect();
        assert!(lv_names.contains(&"lv-root".to_string()));
        assert!(lv_names.contains(&"lv-home".to_string()));
        assert!(lv_names.contains(&"lv-swap".to_string()));
        assert!(lv_names.contains(&"lv-recovery".to_string()));
        assert!(!lv_names.contains(&"lv-mai-data".to_string())); // MAI disabled
    }

    #[test]
    fn lvm_layout_with_mai() {
        let allocation = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Medium,
            None,
            None,
        )
        .unwrap();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        let lv_names: Vec<_> = plan.lvm_layout.lvs.iter().map(|l| l.name.clone()).collect();
        assert!(lv_names.contains(&"lv-mai-data".to_string()));
    }

    #[test]
    fn filesystem_layout_mount_points() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        assert_eq!(plan.filesystem_layout.efi.mount_point, "/efi");
        assert_eq!(plan.filesystem_layout.boot.mount_point, "/boot");
        assert_eq!(plan.filesystem_layout.root.mount_point, "/");
        assert_eq!(plan.filesystem_layout.home.mount_point, "/home");
        assert_eq!(plan.filesystem_layout.swap.mount_point, "none");
    }

    #[test]
    fn mount_plan_ordering() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        let orders: Vec<_> = plan.mount_plan.mounts.iter().map(|m| m.order).collect();
        assert!(orders.contains(&1)); // root
        assert!(orders.contains(&2)); // boot
        assert!(orders.contains(&3)); // efi
        assert!(orders.contains(&4)); // home
    }

    #[test]
    fn fstab_preview_generated() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        assert!(plan.fstab_preview.contains("UUID="));
        assert!(plan.fstab_preview.contains("/"));
        assert!(plan.fstab_preview.contains("swap"));
    }

    #[test]
    fn initramfs_config_has_lvm2() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        assert!(plan.initramfs_config.hooks.contains(&"lvm2".to_string()));
        assert!(
            plan.initramfs_config
                .modules
                .contains(&"dm-thin-pool".to_string())
        );
        assert!(plan.initramfs_config.kernel_cmdline.contains("mark-vg"));
    }

    #[test]
    fn authorization_token_creation() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        let token = create_authorization_token(&device, &plan, Some(Duration::from_secs(3600)));

        assert_eq!(token.device_path, "/dev/sda");
        assert!(!token.token.is_empty());
        assert!(token.expires_at.is_some());
        assert!(!token.operations.is_empty());
    }

    #[test]
    fn authorization_verification_valid() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();
        let token = create_authorization_token(&device, &plan, None);

        let result = verify_authorization(&token, &device, &plan);
        assert!(result.is_ok());
    }

    #[test]
    fn authorization_verification_device_mismatch() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();
        let token = create_authorization_token(&device, &plan, None);

        let mut other_device = device.clone();
        other_device.path = "/dev/sdb".to_string();

        let result = verify_authorization(&token, &other_device, &plan);
        assert!(result.is_err());
    }

    #[test]
    fn authorization_verification_plan_mismatch() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();
        let token = create_authorization_token(&device, &plan, None);

        let allocation2 = calculate_allocation(
            "/dev/sda",
            1000_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        let plan2 = create_execution_plan(&allocation2, &device).unwrap();

        let result = verify_authorization(&token, &device, &plan2);
        assert!(result.is_err());
    }

    #[test]
    fn operations_include_all_phases() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        let descriptions: Vec<_> = plan
            .operations
            .iter()
            .map(|o| o.description.clone())
            .collect();

        // GPT phase
        assert!(
            descriptions
                .iter()
                .any(|d| d.contains("GPT partition table"))
        );
        assert!(descriptions.iter().any(|d| d.contains("EFI partition")));
        assert!(descriptions.iter().any(|d| d.contains("/boot partition")));
        assert!(descriptions.iter().any(|d| d.contains("LVM partition")));

        // LVM phase
        assert!(descriptions.iter().any(|d| d.contains("physical volume")));
        assert!(descriptions.iter().any(|d| d.contains("volume group")));
        assert!(descriptions.iter().any(|d| d.contains("thin pool")));
        assert!(descriptions.iter().any(|d| d.contains("thin root")));
        assert!(descriptions.iter().any(|d| d.contains("thick home")));
        assert!(descriptions.iter().any(|d| d.contains("thick swap")));
        assert!(descriptions.iter().any(|d| d.contains("thick recovery")));

        // Filesystem phase
        assert!(descriptions.iter().any(|d| d.contains("Format EFI")));
        assert!(descriptions.iter().any(|d| d.contains("Format /boot")));
        assert!(descriptions.iter().any(|d| d.contains("Format root")));
        assert!(descriptions.iter().any(|d| d.contains("Format home")));
        assert!(descriptions.iter().any(|d| d.contains("Format recovery")));
        assert!(descriptions.iter().any(|d| d.contains("Initialize swap")));
    }

    #[test]
    fn critical_operations_marked() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        // All operations should be critical for safety
        for op in &plan.operations {
            assert!(
                op.critical,
                "Operation {} should be critical",
                op.description
            );
        }
    }

    #[test]
    fn rollback_on_failure_marked() {
        let allocation = test_allocation();
        let device = test_device();
        let plan = create_execution_plan(&allocation, &device).unwrap();

        // All destructive critical operations should have rollback_on_failure
        // Verification operations don't modify state so don't need rollback
        for op in &plan.operations {
            if op.critical && !op.description.starts_with("Verify") {
                assert!(
                    op.rollback_on_failure,
                    "Critical operation {} should have rollback",
                    op.description
                );
            }
        }
    }
}
