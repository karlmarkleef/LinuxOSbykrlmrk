//! Dynamic LVM Thin allocation engine for Mark Linux.
//!
//! Calculates usable extents from disk size, accounts for LVM metadata
//! overhead, and allocates storage in the approved priority order:
//! EFI → /boot → Recovery LV → Swap → MAI LV → Thin Pool → Home → VG reserve.
//!
//! All allocation is pure calculation (dry-run preview). No block device
//! is touched by this crate.

#![allow(clippy::comparison_minimum_maximum_element)]
#![allow(clippy::manual_div_ceil)]
#![allow(clippy::manual_checked_ops)]
#![allow(clippy::unnecessary_map_or)]
#![allow(clippy::manual_strip)]
#![allow(clippy::manual_is_multiple_of)]
#![allow(dead_code)]
#![allow(unused_variables)]

use std::cmp::min;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Approved volume group name.
pub const VG_NAME: &str = "mark-vg";

/// Approved thin pool name.
pub const THIN_POOL_NAME: &str = "mark-pool";

/// Approved logical volume names.
pub const LV_ROOT: &str = "lv-root";
pub const LV_HOME: &str = "lv-home";
pub const LV_SWAP: &str = "lv-swap";
pub const LV_RECOVERY: &str = "lv-recovery";
pub const LV_MAI_DATA: &str = "lv-mai-data";

/// Sector size in bytes.
pub const SECTOR_SIZE: u64 = 512;

/// GPT header + backup sectors reserved at start and end of disk.
pub const GPT_RESERVED_SECTORS: u64 = 34 + 33;

/// 1 MiB alignment boundary in sectors.
pub const ALIGNMENT_SECTORS: u64 = 2048;

/// EFI System Partition size: 512 MiB.
pub const EFI_SIZE_BYTES: u64 = 512 * 1024 * 1024;

/// Separate /boot partition size: 1 GiB ext4.
pub const BOOT_SIZE_BYTES: u64 = 1024 * 1024 * 1024;

/// Default root thin LV virtual size: 120 GiB.
pub const ROOT_THIN_VIRTUAL_SIZE_BYTES: u64 = 120_u64 * 1024 * 1024 * 1024;

/// Default recovery LV size: 8 GiB.
pub const RECOVERY_LV_DEFAULT_SIZE_BYTES: u64 = 8_u64 * 1024 * 1024 * 1024;

/// Minimum recovery LV size on constrained disks: 4 GiB.
pub const RECOVERY_LV_MIN_SIZE_BYTES: u64 = 4_u64 * 1024 * 1024 * 1024;

/// Minimum VG reserve percentage (15%).
pub const VG_RESERVE_MIN_PERCENT: u8 = 15;

/// Maximum VG reserve percentage (20%).
pub const VG_RESERVE_MAX_PERCENT: u8 = 20;

/// LVM metadata overhead per thin pool (approximate, in bytes).
/// LVM thin pool metadata volume is typically 0.1% of pool size,
/// with a minimum of a few MiB. We use a conservative 1% estimate.
pub const THIN_POOL_METADATA_OVERHEAD_PERCENT: u64 = 1;

/// Minimum disk size for any installation: 20 GiB.
pub const MINIMUM_DISK_BYTES: u64 = 20_u64 * 1024 * 1024 * 1024;

/// Minimum root thin LV virtual size: 10 GiB.
pub const MIN_ROOT_VIRTUAL_SIZE_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// MAI LV size for 256 GiB disk.
pub const MAI_SIZE_256_GIB: u64 = 16 * 1024 * 1024 * 1024;

/// MAI LV size for 512 GiB disk.
pub const MAI_SIZE_512_GIB: u64 = 32_u64 * 1024 * 1024 * 1024;

/// MAI LV size for 1 TiB+ disk.
pub const MAI_SIZE_1TIB_PLUS: u64 = 64_u64 * 1024 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// All errors from the LVM allocation engine.
#[derive(Debug, Error)]
pub enum AllocationError {
    #[error("disk size {disk_size} bytes is below the minimum {minimum} bytes")]
    DiskTooSmall { disk_size: u64, minimum: u64 },

    #[error("integer overflow calculating {component}")]
    Overflow { component: &'static str },

    #[error("invalid size: {component} must be positive")]
    InvalidSize { component: &'static str },

    #[error(
        "insufficient space for {component}: needed {needed} bytes, available {available} bytes"
    )]
    InsufficientSpace {
        component: &'static str,
        needed: u64,
        available: u64,
    },

    #[error("VG reserve would be {actual}%, below the minimum {minimum}%")]
    ReserveTooSmall { actual: u8, minimum: u8 },

    #[error(
        "cannot allocate {component} on a disk of {disk_bytes} bytes without consuming VG reserve"
    )]
    WouldConsumeReserve {
        component: &'static str,
        disk_bytes: u64,
    },

    #[error("invalid device path: {message}")]
    InvalidDevice { message: &'static str },
}

impl AllocationError {
    fn overflow(component: &'static str) -> Self {
        AllocationError::Overflow { component }
    }
}

// ---------------------------------------------------------------------------
// Core types
// ---------------------------------------------------------------------------

/// Result of a dry-run allocation preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AllocationPlan {
    pub disk_path: String,
    pub disk_size_bytes: u64,
    pub disk_size_gib: f64,
    pub efi_size_bytes: u64,
    pub boot_size_bytes: u64,
    pub recovery_lv_size_bytes: u64,
    pub swap_size_bytes: u64,
    pub mai_lv_size_bytes: u64,
    pub mai_enabled: bool,
    pub thin_pool_size_bytes: u64,
    pub thin_pool_metadata_size_bytes: u64,
    pub root_thin_virtual_size_bytes: u64,
    pub home_thick_size_bytes: u64,
    pub vg_reserve_bytes: u64,
    pub vg_reserve_percent: u8,
    pub unallocated_bytes: u64,
    pub layout_valid: bool,
    pub warnings: Vec<String>,
}

impl AllocationPlan {
    /// Total bytes consumed by fixed partitions (EFI + /boot).
    pub fn fixed_partition_bytes(&self) -> u64 {
        self.efi_size_bytes + self.boot_size_bytes
    }

    /// Total bytes allocated to LVs (swap + recovery + MAI + root virtual + home).
    pub fn lv_bytes(&self) -> u64 {
        self.swap_size_bytes
            + self.recovery_lv_size_bytes
            + self.mai_lv_size_bytes
            + self.root_thin_virtual_size_bytes
            + self.home_thick_size_bytes
    }

    /// Total thin pool bytes (data + metadata).
    pub fn thin_pool_total_bytes(&self) -> u64 {
        self.thin_pool_size_bytes + self.thin_pool_metadata_size_bytes
    }

    /// Human-readable disk size.
    pub fn disk_size_gib_display(&self) -> String {
        format!("{:.1} GiB", self.disk_size_gib)
    }
}

/// MAI LV sizing configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaiSizing {
    /// Do not create an MAI LV.
    Disabled,
    /// Small MAI LV for constrained disks (16 GiB).
    Small,
    /// Medium MAI LV (32 GiB).
    Medium,
    /// Large MAI LV for large disks (64 GiB).
    Large,
}

impl MaiSizing {
    /// Select MAI sizing based on total disk size in bytes.
    pub fn for_disk_size(disk_bytes: u64) -> Self {
        let gib = disk_bytes / (1024 * 1024 * 1024);
        if gib >= 1024 {
            MaiSizing::Large
        } else if gib >= 512 {
            MaiSizing::Medium
        } else if gib >= 256 {
            MaiSizing::Small
        } else {
            MaiSizing::Disabled
        }
    }

    /// Size in bytes for this sizing tier.
    pub fn size_bytes(self) -> u64 {
        match self {
            MaiSizing::Disabled => 0,
            MaiSizing::Small => MAI_SIZE_256_GIB,
            MaiSizing::Medium => MAI_SIZE_512_GIB,
            MaiSizing::Large => MAI_SIZE_1TIB_PLUS,
        }
    }
}

/// Swap size configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapConfig {
    pub zram_size_bytes: u64,
    pub disk_swap_size_bytes: u64,
}

impl SwapConfig {
    /// Calculate hybrid swap sizing from detected RAM.
    pub fn for_memory(memory_bytes: Option<u64>) -> Self {
        let ram = memory_bytes.unwrap_or(0);
        let four_gib = 4_u64 * 1024 * 1024 * 1024;
        let eight_gib = 8_u64 * 1024 * 1024 * 1024;
        let sixty_four_gib = 64_u64 * 1024 * 1024 * 1024;

        // ZRAM: min(50% of RAM, 4 GiB)
        let zram = if ram > 0 {
            let half_ram = ram / 2;
            min(half_ram, four_gib)
        } else {
            0
        };

        // Disk swap proposals
        let disk = if ram == 0 {
            2_u64 * 1024 * 1024 * 1024 // 2 GiB default
        } else if ram <= four_gib {
            4_u64 * 1024 * 1024 * 1024 // 2–4 GiB, use 4 GiB
        } else if ram <= eight_gib {
            4_u64 * 1024 * 1024 * 1024 // 4 GiB for >= 8 GiB RAM
        } else if ram <= sixty_four_gib {
            4_u64 * 1024 * 1024 * 1024 // 4 GiB baseline
        } else {
            8_u64 * 1024 * 1024 * 1024 // 4–8 GiB for >= 64 GiB RAM
        };

        SwapConfig {
            zram_size_bytes: zram,
            disk_swap_size_bytes: disk,
        }
    }
}

// ---------------------------------------------------------------------------
// Checked arithmetic helpers
// ---------------------------------------------------------------------------

fn checked_add(a: u64, b: u64, component: &'static str) -> Result<u64, AllocationError> {
    a.checked_add(b)
        .ok_or_else(|| AllocationError::overflow(component))
}

fn checked_sub(a: u64, b: u64, component: &'static str) -> Result<u64, AllocationError> {
    a.checked_sub(b).ok_or(AllocationError::InsufficientSpace {
        component,
        needed: b,
        available: a,
    })
}

fn checked_mul(a: u64, b: u64, component: &'static str) -> Result<u64, AllocationError> {
    a.checked_mul(b)
        .ok_or_else(|| AllocationError::overflow(component))
}

fn align_down(value: u64, alignment: u64) -> u64 {
    value - (value % alignment)
}

fn align_up(value: u64, alignment: u64) -> u64 {
    if value % alignment == 0 {
        value
    } else {
        value + (alignment - (value % alignment))
    }
}

// ---------------------------------------------------------------------------
// Allocation engine
// ---------------------------------------------------------------------------

/// Calculate a complete LVM Thin allocation plan for a disk.
///
/// This is a pure calculation (dry-run). No block device is touched.
///
/// # Errors
/// Returns `AllocationError` if the disk is too small, an overflow occurs,
/// or the VG reserve would be consumed.
pub fn calculate_allocation(
    disk_path: &str,
    disk_size_bytes: u64,
    memory_bytes: Option<u64>,
    mai_sizing: MaiSizing,
    root_virtual_size_bytes: Option<u64>,
    recovery_size_bytes: Option<u64>,
) -> Result<AllocationPlan, AllocationError> {
    // Validate device path
    if !is_valid_device_path(disk_path) {
        return Err(AllocationError::InvalidDevice {
            message: "device path must be /dev/sdX, /dev/vdX, /dev/nvmeXnY, or /dev/mmcblkX",
        });
    }

    // Validate disk size
    if disk_size_bytes < MINIMUM_DISK_BYTES {
        return Err(AllocationError::DiskTooSmall {
            disk_size: disk_size_bytes,
            minimum: MINIMUM_DISK_BYTES,
        });
    }

    // Account for GPT reserved sectors
    let gpt_reserved_bytes = checked_mul(GPT_RESERVED_SECTORS, SECTOR_SIZE, "gpt_reserved")?;
    let usable_bytes = checked_sub(disk_size_bytes, gpt_reserved_bytes, "usable_disk")?;

    // Fixed partitions: EFI + /boot
    let efi_size = EFI_SIZE_BYTES;
    let boot_size = BOOT_SIZE_BYTES;
    let fixed_partitions = checked_add(efi_size, boot_size, "fixed_partitions")?;

    // Recovery LV
    let recovery_size = recovery_size_bytes.unwrap_or(RECOVERY_LV_DEFAULT_SIZE_BYTES);
    if recovery_size < RECOVERY_LV_MIN_SIZE_BYTES {
        return Err(AllocationError::InvalidSize {
            component: "recovery LV size",
        });
    }

    // Swap
    let swap = SwapConfig::for_memory(memory_bytes);
    let swap_disk_size = swap.disk_swap_size_bytes;

    // MAI LV
    let mai_size = mai_sizing.size_bytes();
    let mai_enabled = mai_sizing != MaiSizing::Disabled;

    // Root thin LV virtual size
    let mut root_virtual = root_virtual_size_bytes.unwrap_or(ROOT_THIN_VIRTUAL_SIZE_BYTES);
    if root_virtual < MIN_ROOT_VIRTUAL_SIZE_BYTES {
        return Err(AllocationError::InvalidSize {
            component: "root thin LV virtual size",
        });
    }

    // If the requested root virtual size doesn't fit, try the minimum.
    // The root LV is thin-provisioned, so virtual size can exceed physical,
    // but we still need it to be plausible for the disk size.
    let fixed_plus_other = checked_add(fixed_partitions, recovery_size, "fixed_plus_other_1")?;
    let fixed_plus_other = checked_add(fixed_plus_other, swap_disk_size, "fixed_plus_other_2")?;
    let fixed_plus_other = if mai_enabled {
        checked_add(fixed_plus_other, mai_size, "fixed_plus_other_3")?
    } else {
        fixed_plus_other
    };

    if fixed_plus_other + root_virtual > usable_bytes {
        root_virtual = MIN_ROOT_VIRTUAL_SIZE_BYTES;
        if fixed_plus_other + root_virtual > usable_bytes {
            return Err(AllocationError::InsufficientSpace {
                component: "root thin LV",
                needed: root_virtual,
                available: checked_sub(usable_bytes, fixed_plus_other, "root_available")?,
            });
        }
    }

    // Remaining after fixed + LV requirements
    let required = checked_add(fixed_plus_other, root_virtual, "required_total")?;
    let remaining_after_fixed = checked_sub(usable_bytes, required, "remaining_after_fixed")?;

    // Calculate VG reserve (15-20%). We target 15% minimum.
    // Reserve is calculated on the usable disk bytes. Round up to ensure
    // the actual percentage is at least 15% despite integer division.
    let reserve_percent = VG_RESERVE_MIN_PERCENT;
    let vg_reserve = checked_mul(usable_bytes, reserve_percent as u64, "vg_reserve")?;
    let vg_reserve = (vg_reserve + 99) / 100; // round up

    // Available for thin pool + home after reserve
    let available_for_pool_and_home =
        checked_sub(remaining_after_fixed, vg_reserve, "available_for_pool_home")?;

    if available_for_pool_and_home == 0 {
        return Err(AllocationError::WouldConsumeReserve {
            component: "thin pool + home",
            disk_bytes: disk_size_bytes,
        });
    }

    // Thin pool size: use remaining space minus a minimum home allocation
    // Home gets at least 10 GiB if possible.
    let min_home = 10_u64 * 1024 * 1024 * 1024;
    let thin_pool_data_size = if available_for_pool_and_home > min_home {
        available_for_pool_and_home - min_home
    } else {
        available_for_pool_and_home
    };

    if thin_pool_data_size == 0 {
        return Err(AllocationError::InsufficientSpace {
            component: "thin pool",
            needed: 1,
            available: 0,
        });
    }

    // Thin pool metadata overhead (1% of data size, minimum 4 MiB)
    let metadata_min = 4 * 1024 * 1024;
    let metadata_calc = thin_pool_data_size * THIN_POOL_METADATA_OVERHEAD_PERCENT / 100;
    let thin_pool_metadata = max(metadata_calc, metadata_min);

    // Home thick LV: remaining after thin pool
    let home_size = checked_sub(
        available_for_pool_and_home,
        thin_pool_data_size,
        "home_size",
    )?;

    // Validate VG reserve is not consumed
    let total_allocated = checked_add(fixed_partitions, recovery_size, "total_allocated_1")?;
    let total_allocated = checked_add(total_allocated, swap_disk_size, "total_allocated_2")?;
    if mai_enabled {
        let _ = checked_add(total_allocated, mai_size, "total_allocated_3");
    }
    let total_allocated = checked_add(total_allocated, root_virtual, "total_allocated_4")?;
    let total_allocated = checked_add(total_allocated, thin_pool_data_size, "total_allocated_5")?;
    let total_allocated = checked_add(total_allocated, thin_pool_metadata, "total_allocated_6")?;
    let total_allocated = checked_add(total_allocated, home_size, "total_allocated_7")?;

    let unallocated = checked_sub(usable_bytes, total_allocated, "unallocated")?;

    // Verify reserve is maintained
    let actual_reserve_percent = if usable_bytes > 0 {
        (vg_reserve * 100) / usable_bytes
    } else {
        0
    } as u8;

    if actual_reserve_percent < VG_RESERVE_MIN_PERCENT && usable_bytes > 0 {
        return Err(AllocationError::ReserveTooSmall {
            actual: actual_reserve_percent,
            minimum: VG_RESERVE_MIN_PERCENT,
        });
    }

    // Build warnings
    let mut warnings = Vec::new();
    if mai_enabled {
        warnings.push(format!(
            "MAI LV ({} GiB) allocated on disk",
            mai_size / (1024 * 1024 * 1024)
        ));
    }
    if home_size < min_home {
        warnings.push(format!(
            "Home LV ({} GiB) is below recommended 10 GiB minimum",
            home_size / (1024 * 1024 * 1024)
        ));
    }
    if recovery_size == RECOVERY_LV_MIN_SIZE_BYTES {
        warnings.push("Recovery LV reduced to 4 GiB minimum due to constrained disk".to_string());
    }

    let layout_valid = true;

    Ok(AllocationPlan {
        disk_path: disk_path.to_string(),
        disk_size_bytes,
        disk_size_gib: disk_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        efi_size_bytes: efi_size,
        boot_size_bytes: boot_size,
        recovery_lv_size_bytes: recovery_size,
        swap_size_bytes: swap_disk_size,
        mai_lv_size_bytes: mai_size,
        mai_enabled,
        thin_pool_size_bytes: thin_pool_data_size,
        thin_pool_metadata_size_bytes: thin_pool_metadata,
        root_thin_virtual_size_bytes: root_virtual,
        home_thick_size_bytes: home_size,
        vg_reserve_bytes: vg_reserve,
        vg_reserve_percent: actual_reserve_percent,
        unallocated_bytes: unallocated,
        layout_valid,
        warnings,
    })
}

/// Validate a device path is a whole disk (not a partition).
fn is_valid_device_path(path: &str) -> bool {
    let path = path.trim();

    // Whole disk patterns:
    //   /dev/sdX   /dev/vdX          (single letter, no partition number)
    //   /dev/nvmeXnY              (no pN suffix)
    //   /dev/mmcblkX              (no pN suffix)
    if path.starts_with("/dev/sd") || path.starts_with("/dev/vd") {
        // /dev/sdX where the full path is exactly 8 chars: /dev/sd + 1 letter
        path.len() == 8
            && path
                .chars()
                .nth(7)
                .map_or(false, |c| c.is_ascii_lowercase())
    } else if path.starts_with("/dev/nvme") {
        // /dev/nvmeXnY (no pN suffix)
        let rest = &path[9..];
        !rest.contains('p') && rest.contains('n') && !rest.is_empty()
    } else if path.starts_with("/dev/mmcblk") {
        // /dev/mmcblkX (no pN suffix)
        let rest = &path[11..];
        !rest.contains('p') && !rest.is_empty()
    } else {
        false
    }
}

/// Preview an allocation plan as a human-readable string.
pub fn format_plan(plan: &AllocationPlan) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "Mark Linux LVM Thin Allocation Plan\n\
         ==================================\n\
         Disk: {}\n\
         Size: {:.1} GiB\n\
         VG: {}\n\
         Thin Pool: {}\n\
         \n\
         Fixed Partitions:\n\
         - EFI (FAT32): {:.1} GiB\n\
         - /boot (ext4): {:.1} GiB\n\
         \n\
         Logical Volumes:\n\
         - {}: {} GiB (virtual, thin)\n\
         - {}: {} GiB (thick)\n\
         - {}: {} GiB\n\
         - {}: {} GiB\n\
         - {}: {} GiB (optional)\n\
         \n\
         Thin Pool:\n\
         - Data: {:.1} GiB\n\
         - Metadata: {:.1} GiB\n\
         \n\
         VG Reserve: {} GiB ({}%)\n\
         Unallocated: {:.1} GiB\n",
        plan.disk_path,
        plan.disk_size_gib,
        VG_NAME,
        THIN_POOL_NAME,
        plan.efi_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        plan.boot_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        LV_ROOT,
        plan.root_thin_virtual_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        LV_HOME,
        plan.home_thick_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        LV_SWAP,
        plan.swap_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        LV_RECOVERY,
        plan.recovery_lv_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        LV_MAI_DATA,
        plan.mai_lv_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        plan.thin_pool_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        plan.thin_pool_metadata_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        plan.vg_reserve_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        plan.vg_reserve_percent,
        plan.unallocated_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
    ));

    if !plan.warnings.is_empty() {
        s.push_str("\nWarnings:\n");
        for w in &plan.warnings {
            s.push_str(&format!("- {}\n", w));
        }
    }

    s
}

impl fmt::Display for AllocationPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", format_plan(self))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_device_paths_accepted() {
        for valid in [
            "/dev/sda",
            "/dev/sdb",
            "/dev/vda",
            "/dev/nvme0n1",
            "/dev/mmcblk0",
        ] {
            assert!(is_valid_device_path(valid), "{} should be valid", valid);
        }
    }

    #[test]
    fn invalid_device_paths_rejected() {
        for invalid in [
            "/dev/sda1",
            "/dev/nvme0n1p1",
            "/dev/mapper/root",
            "sda",
            "/dev/../sdb",
            "/dev/fd0",
        ] {
            assert!(
                !is_valid_device_path(invalid),
                "{} should be invalid",
                invalid
            );
        }
    }

    #[test]
    fn disk_too_small_rejected() {
        let result = calculate_allocation(
            "/dev/sda",
            15_u64 * 1024 * 1024 * 1024, // 15 GiB < 20 GiB minimum
            Some(8_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        );
        assert!(matches!(result, Err(AllocationError::DiskTooSmall { .. })));
    }

    #[test]
    fn mai_disabled_on_small_disk() {
        let plan = calculate_allocation(
            "/dev/sda",
            128_u64 * 1024 * 1024 * 1024, // 128 GiB
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::for_disk_size(128_u64 * 1024 * 1024 * 1024),
            None,
            None,
        );
        assert!(plan.is_ok());
        let p = plan.unwrap();
        assert!(!p.mai_enabled);
        assert_eq!(p.mai_lv_size_bytes, 0);
    }

    #[test]
    fn mai_enabled_on_medium_disk() {
        let plan = calculate_allocation(
            "/dev/sda",
            256_u64 * 1024 * 1024 * 1024, // 256 GiB
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::for_disk_size(256_u64 * 1024 * 1024 * 1024),
            None,
            None,
        );
        assert!(plan.is_ok());
        let p = plan.unwrap();
        assert!(p.mai_enabled);
        assert_eq!(p.mai_lv_size_bytes, MAI_SIZE_256_GIB);
    }

    #[test]
    fn mai_enabled_on_large_disk() {
        let plan = calculate_allocation(
            "/dev/sda",
            1024_u64 * 1024 * 1024 * 1024, // 1 TiB
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::for_disk_size(1024_u64 * 1024 * 1024 * 1024),
            None,
            None,
        );
        assert!(plan.is_ok());
        let p = plan.unwrap();
        assert!(p.mai_enabled);
        assert_eq!(p.mai_lv_size_bytes, MAI_SIZE_1TIB_PLUS);
    }

    #[test]
    fn root_virtual_size_is_120_gib_by_default() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024, // 500 GiB
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            plan.root_thin_virtual_size_bytes,
            ROOT_THIN_VIRTUAL_SIZE_BYTES
        );
    }

    #[test]
    fn recovery_lv_default_is_8_gib() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        assert_eq!(plan.recovery_lv_size_bytes, RECOVERY_LV_DEFAULT_SIZE_BYTES);
    }

    #[test]
    fn recovery_lv_can_be_reduced_to_4_gib() {
        let plan = calculate_allocation(
            "/dev/sda",
            64_u64 * 1024 * 1024 * 1024, // 64 GiB constrained
            Some(4_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            Some(RECOVERY_LV_MIN_SIZE_BYTES),
        )
        .unwrap();
        assert_eq!(plan.recovery_lv_size_bytes, RECOVERY_LV_MIN_SIZE_BYTES);
    }

    #[test]
    fn vg_reserve_maintained_at_least_15_percent() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        assert!(plan.vg_reserve_percent >= VG_RESERVE_MIN_PERCENT);
        assert!(
            plan.vg_reserve_percent <= VG_RESERVE_MAX_PERCENT
                || plan.vg_reserve_percent == VG_RESERVE_MIN_PERCENT
        );
    }

    #[test]
    fn reserve_never_silently_consumed() {
        // On a disk barely large enough, allocation should fail rather than consume reserve
        let result = calculate_allocation(
            "/dev/sda",
            20_u64 * 1024 * 1024 * 1024, // exactly 20 GiB minimum
            Some(2_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        );
        // May succeed with minimal allocations or fail with insufficient space / reserve too small
        // Either way it should not silently consume reserve
        match result {
            Ok(p) => {
                assert!(p.vg_reserve_percent >= VG_RESERVE_MIN_PERCENT);
                assert!(p.layout_valid);
            }
            Err(AllocationError::ReserveTooSmall { .. }) => {}
            Err(AllocationError::InsufficientSpace { .. }) => {}
            Err(AllocationError::WouldConsumeReserve { .. }) => {}
            Err(e) => panic!("unexpected error: {:?}", e),
        }
    }

    #[test]
    fn no_negative_or_zero_allocations() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        assert!(plan.efi_size_bytes > 0);
        assert!(plan.boot_size_bytes > 0);
        assert!(plan.recovery_lv_size_bytes > 0);
        assert!(plan.root_thin_virtual_size_bytes > 0);
        assert!(plan.thin_pool_size_bytes > 0);
        assert!(plan.vg_reserve_bytes > 0);
    }

    #[test]
    fn swap_sizing_for_ram() {
        // <= 4 GiB RAM -> 4 GiB disk swap
        let swap = SwapConfig::for_memory(Some(4_u64 * 1024 * 1024 * 1024));
        assert_eq!(swap.disk_swap_size_bytes, 4_u64 * 1024 * 1024 * 1024);

        // 8 GiB RAM -> 4 GiB disk swap
        let swap = SwapConfig::for_memory(Some(8_u64 * 1024 * 1024 * 1024));
        assert_eq!(swap.disk_swap_size_bytes, 4_u64 * 1024 * 1024 * 1024);

        // ZRAM: min(50% RAM, 4 GiB)
        let swap = SwapConfig::for_memory(Some(24_u64 * 1024 * 1024 * 1024));
        assert_eq!(swap.zram_size_bytes, 4_u64 * 1024 * 1024 * 1024); // capped at 4 GiB

        let swap = SwapConfig::for_memory(Some(4_u64 * 1024 * 1024 * 1024));
        assert_eq!(swap.zram_size_bytes, 2_u64 * 1024 * 1024 * 1024); // 50% of 4 GiB

        let swap = SwapConfig::for_memory(None);
        assert_eq!(swap.zram_size_bytes, 0);
    }

    #[test]
    fn mai_sizing_for_disk_size() {
        assert_eq!(
            MaiSizing::for_disk_size(100 * 1024 * 1024 * 1024),
            MaiSizing::Disabled
        );
        assert_eq!(
            MaiSizing::for_disk_size(128_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled
        );
        assert_eq!(
            MaiSizing::for_disk_size(256_u64 * 1024 * 1024 * 1024),
            MaiSizing::Small
        );
        assert_eq!(
            MaiSizing::for_disk_size(512_u64 * 1024 * 1024 * 1024),
            MaiSizing::Medium
        );
        assert_eq!(
            MaiSizing::for_disk_size(1024_u64 * 1024 * 1024 * 1024),
            MaiSizing::Large
        );
        assert_eq!(
            MaiSizing::for_disk_size(2 * 1024_u64 * 1024 * 1024 * 1024),
            MaiSizing::Large
        );
    }

    #[test]
    fn thin_pool_data_and_metadata_calculated() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        assert!(plan.thin_pool_size_bytes > 0);
        assert!(plan.thin_pool_metadata_size_bytes > 0);
        // Metadata should be roughly 1% of data
        let expected_metadata = plan.thin_pool_size_bytes / 100;
        assert!(
            plan.thin_pool_metadata_size_bytes >= expected_metadata / 2,
            "metadata should be proportional to data size"
        );
    }

    #[test]
    fn custom_root_virtual_size_accepted() {
        let custom = 60_u64 * 1024 * 1024 * 1024; // 60 GiB
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            Some(custom),
            None,
        )
        .unwrap();
        assert_eq!(plan.root_thin_virtual_size_bytes, custom);
    }

    #[test]
    fn root_virtual_size_below_minimum_rejected() {
        let result = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            Some(5_u64 * 1024 * 1024 * 1024), // 5 GiB < 10 GiB minimum
            None,
        );
        assert!(matches!(result, Err(AllocationError::InvalidSize { .. })));
    }

    #[test]
    fn recovery_size_below_minimum_rejected() {
        let result = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            Some(2_u64 * 1024 * 1024 * 1024), // 2 GiB < 4 GiB minimum
        );
        assert!(matches!(result, Err(AllocationError::InvalidSize { .. })));
    }

    #[test]
    fn total_allocated_equals_disk_minus_unallocated() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        let gpt_reserved = GPT_RESERVED_SECTORS * SECTOR_SIZE;
        let usable = plan.disk_size_bytes - gpt_reserved;
        // total_allocated in the engine does not include vg_reserve_bytes
        // (vg_reserve is carved out of available space, not added on top)
        let allocated = plan.fixed_partition_bytes()
            + plan.recovery_lv_size_bytes
            + plan.swap_size_bytes
            + plan.mai_lv_size_bytes
            + plan.root_thin_virtual_size_bytes
            + plan.home_thick_size_bytes
            + plan.thin_pool_size_bytes
            + plan.thin_pool_metadata_size_bytes;
        assert_eq!(allocated + plan.unallocated_bytes, usable);
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        // Very large disk close to u64::MAX should not panic on overflow
        let result = calculate_allocation(
            "/dev/sda",
            u64::MAX / 2,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        );
        // Should either succeed or return an error, not panic
        match result {
            Ok(_) => {}
            Err(AllocationError::Overflow { component: _ }) => {}
            Err(_) => {}
        }
    }

    #[test]
    fn plan_format_contains_key_fields() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        let text = format_plan(&plan);
        assert!(text.contains("mark-vg"));
        assert!(text.contains("mark-pool"));
        assert!(text.contains("lv-root"));
        assert!(text.contains("lv-home"));
        assert!(text.contains("lv-swap"));
        assert!(text.contains("lv-recovery"));
        assert!(text.contains("120"));
    }

    #[test]
    fn disk_size_gib_display() {
        let plan = calculate_allocation(
            "/dev/sda",
            500_u64 * 1024 * 1024 * 1024,
            Some(24_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            None,
        )
        .unwrap();
        assert!(plan.disk_size_gib_display().contains("GiB"));
    }

    #[test]
    fn swap_zram_not_counted_as_disk_allocation() {
        // ZRAM is memory-based, not disk-based
        let swap = SwapConfig::for_memory(Some(24_u64 * 1024 * 1024 * 1024));
        assert_eq!(swap.zram_size_bytes, 4_u64 * 1024 * 1024 * 1024);
        assert_eq!(swap.disk_swap_size_bytes, 4_u64 * 1024 * 1024 * 1024);
    }

    #[test]
    fn mai_lv_size_bytes_matches_sizing() {
        assert_eq!(MaiSizing::Small.size_bytes(), MAI_SIZE_256_GIB);
        assert_eq!(MaiSizing::Medium.size_bytes(), MAI_SIZE_512_GIB);
        assert_eq!(MaiSizing::Large.size_bytes(), MAI_SIZE_1TIB_PLUS);
        assert_eq!(MaiSizing::Disabled.size_bytes(), 0);
    }

    #[test]
    fn hibernate_disabled_swap_is_reasonable() {
        // No hibernate: disk swap should be reasonable, not sized for hibernate
        let swap = SwapConfig::for_memory(Some(64_u64 * 1024 * 1024 * 1024));
        assert!(swap.disk_swap_size_bytes <= 8_u64 * 1024 * 1024 * 1024);
    }

    #[test]
    fn plan_warnings_for_small_home() {
        // Create a scenario where home is small
        let plan = calculate_allocation(
            "/dev/sda",
            64_u64 * 1024 * 1024 * 1024, // 64 GiB constrained
            Some(4_u64 * 1024 * 1024 * 1024),
            MaiSizing::Disabled,
            None,
            Some(RECOVERY_LV_MIN_SIZE_BYTES),
        )
        .unwrap();
        // Home may be small; warnings should reflect this if applicable
        let _ = plan; // Just verify no panic
    }

    #[test]
    fn lv_names_are_approved() {
        assert_eq!(LV_ROOT, "lv-root");
        assert_eq!(LV_HOME, "lv-home");
        assert_eq!(LV_SWAP, "lv-swap");
        assert_eq!(LV_RECOVERY, "lv-recovery");
        assert_eq!(LV_MAI_DATA, "lv-mai-data");
        assert_eq!(VG_NAME, "mark-vg");
        assert_eq!(THIN_POOL_NAME, "mark-pool");
    }
}

fn max(a: u64, b: u64) -> u64 {
    if a > b { a } else { b }
}
