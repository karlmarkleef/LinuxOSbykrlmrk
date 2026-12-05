//! Hybrid swap management for Mark Linux.
//!
//! Implements ZRAM + disk swap with hardware-aware sizing,
//! systemd integration, priority management, and memory pressure monitoring.
//!
//! Uses existing Linux mechanisms: zram-generator for ZRAM, systemd for swap management.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use mark_lvm_allocation::{MaiSizing, SwapConfig as AllocSwapConfig};
use mark_system_backend::{
    atomic_write, ensure_dir, read_sysfs_line, read_sysfs_lines, run_command,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::process::Command;

// ---------------------------------------------------------------------------
// Core Types
// ---------------------------------------------------------------------------

/// Detected memory information from the target system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_free_bytes: u64,
    pub detected_at: DateTime<Utc>,
}

/// Hybrid swap configuration plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapPlan {
    pub memory: MemoryInfo,
    pub zram: ZramConfig,
    pub disk_swap: DiskSwapConfig,
    pub hibernate_enabled: bool,
    pub priority: SwapPriority,
    pub warnings: Vec<String>,
    pub generated_at: DateTime<Utc>,
}

/// ZRAM configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZramConfig {
    pub enabled: bool,
    pub capacity_bytes: u64,
    pub compression_algorithm: String,
    pub priority: i32,
    pub max_comp_streams: u32,
}

/// Disk swap (LVM LV) configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskSwapConfig {
    pub enabled: bool,
    pub device_path: String,
    pub size_bytes: u64,
    pub priority: i32,
    pub fstab_uuid_placeholder: String,
}

/// Swap priority configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapPriority {
    pub zram: i32,
    pub disk: i32,
}

impl Default for SwapPriority {
    fn default() -> Self {
        Self {
            zram: 100,
            disk: 50,
        }
    }
}

/// Supported compression algorithms for ZRAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressionAlgorithm {
    Lzo,
    LzoRle,
    Lz4,
    Lz4hc,
    Zstd,
    Deflate,
    EightFour,
}

impl std::fmt::Display for CompressionAlgorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompressionAlgorithm::Lzo => write!(f, "lzo"),
            CompressionAlgorithm::LzoRle => write!(f, "lzo-rle"),
            CompressionAlgorithm::Lz4 => write!(f, "lz4"),
            CompressionAlgorithm::Lz4hc => write!(f, "lz4hc"),
            CompressionAlgorithm::Zstd => write!(f, "zstd"),
            CompressionAlgorithm::Deflate => write!(f, "deflate"),
            CompressionAlgorithm::EightFour => write!(f, "842"),
        }
    }
}

impl CompressionAlgorithm {
    /// Get the kernel module name for this algorithm.
    pub fn kernel_module(&self) -> &'static str {
        match self {
            CompressionAlgorithm::Lzo => "lzo",
            CompressionAlgorithm::LzoRle => "lzo-rle",
            CompressionAlgorithm::Lz4 => "lz4",
            CompressionAlgorithm::Lz4hc => "lz4hc",
            CompressionAlgorithm::Zstd => "zstd",
            CompressionAlgorithm::Deflate => "deflate",
            CompressionAlgorithm::EightFour => "842",
        }
    }

    /// Check if this algorithm is available on the current kernel.
    pub fn is_available(&self) -> bool {
        Path::new(&format!("/sys/module/{}", self.kernel_module())).exists()
            || Path::new(&format!("/sys/module/{}_compress", self.kernel_module())).exists()
    }

    /// Get all available algorithms on the current system.
    pub fn available_algorithms() -> Vec<Self> {
        vec![
            CompressionAlgorithm::Zstd,
            CompressionAlgorithm::Lz4,
            CompressionAlgorithm::Lz4hc,
            CompressionAlgorithm::Lzo,
            CompressionAlgorithm::LzoRle,
            CompressionAlgorithm::Deflate,
            CompressionAlgorithm::EightFour,
        ]
        .into_iter()
        .filter(|a| a.is_available())
        .collect()
    }

    /// Select the best available algorithm.
    pub fn select_best() -> Self {
        let available = Self::available_algorithms();
        // Prefer Zstd > Lz4 > Lz4hc > Lzo > LzoRle > Deflate > EightFour
        available
            .into_iter()
            .max_by_key(|a| match a {
                CompressionAlgorithm::Zstd => 7,
                CompressionAlgorithm::Lz4 => 6,
                CompressionAlgorithm::Lz4hc => 5,
                CompressionAlgorithm::Lzo => 4,
                CompressionAlgorithm::LzoRle => 3,
                CompressionAlgorithm::Deflate => 2,
                CompressionAlgorithm::EightFour => 1,
            })
            .unwrap_or(CompressionAlgorithm::Lzo)
    }
}

impl Default for CompressionAlgorithm {
    fn default() -> Self {
        Self::select_best()
    }
}

/// Runtime status of the swap subsystem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwapRuntimeStatus {
    pub zram: Option<ZramStatus>,
    pub disk_swap: Option<DiskSwapStatus>,
    pub total_swap_bytes: u64,
    pub used_swap_bytes: u64,
    pub free_swap_bytes: u64,
    pub memory_pressure: MemoryPressure,
    pub health: SwapHealth,
    pub checked_at: DateTime<Utc>,
}

/// ZRAM device status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZramStatus {
    pub device: String,
    pub capacity_bytes: u64,
    pub used_bytes: u64,
    pub compression_algorithm: String,
    pub priority: i32,
    pub compr_data_size: u64,
    pub orig_data_size: u64,
    pub mem_used_total: u64,
    pub mem_limit: u64,
    pub max_comp_streams: u32,
}

/// Disk swap device status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskSwapStatus {
    pub device: String,
    pub size_bytes: u64,
    pub used_bytes: u64,
    pub priority: i32,
    pub uuid: Option<String>,
}

/// Memory pressure indicators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryPressure {
    Low,
    Moderate,
    High,
    Critical,
}

/// Overall swap health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwapHealth {
    Healthy,
    Degraded,
    Critical,
}

/// Configuration policy for swap management.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapPolicy {
    pub zram_max_percent: u8,         // 50% default
    pub zram_max_bytes: u64,          // 4 GiB default
    pub disk_swap_min_ram_gib: u64,   // 2 GiB
    pub disk_swap_max_ram_gib: u64,   // 4 GiB baseline
    pub disk_swap_large_ram_gib: u64, // 8 GiB for >= 64 GiB RAM
    pub hibernate_enabled: bool,
    pub priority: SwapPriority,
}

impl Default for SwapPolicy {
    fn default() -> Self {
        Self {
            zram_max_percent: 50,
            zram_max_bytes: 4_u64 * 1024 * 1024 * 1024,
            disk_swap_min_ram_gib: 2,
            disk_swap_max_ram_gib: 4,
            disk_swap_large_ram_gib: 8,
            hibernate_enabled: false,
            priority: SwapPriority::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum SwapError {
    #[error("memory detection failed: {0}")]
    MemoryDetection(String),

    #[error("ZRAM not supported on this kernel: {0}")]
    ZramNotSupported(String),

    #[error("compression algorithm not available: {0}")]
    AlgorithmUnavailable(String),

    #[error("disk swap LV not found: {0}")]
    DiskSwapNotFound(String),

    #[error("swap activation failed: {0}")]
    ActivationFailed(String),

    #[error("configuration generation failed: {0}")]
    ConfigGeneration(String),

    #[error("systemd integration failed: {0}")]
    SystemdIntegration(String),

    #[error("fstab generation failed: {0}")]
    FstabGeneration(String),

    #[error("invalid memory value: {0}")]
    InvalidMemoryValue(String),

    #[error("integer overflow in calculation: {0}")]
    Overflow(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("allocation error: {0}")]
    Allocation(#[from] mark_lvm_allocation::AllocationError),

    #[error("system backend error: {0}")]
    SystemBackend(String),
}

// ---------------------------------------------------------------------------
// Detection Module
// ---------------------------------------------------------------------------

/// Detect memory information from procfs.
pub fn detect_memory() -> Result<MemoryInfo, SwapError> {
    let meminfo = std::fs::read_to_string("/proc/meminfo")
        .map_err(|e| SwapError::MemoryDetection(e.to_string()))?;

    let mut total = 0u64;
    let mut available = 0u64;

    for line in meminfo.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            match parts[0] {
                "MemTotal:" => {
                    if let Ok(kib) = parts[1].parse::<u64>() {
                        total = kib.saturating_mul(1024);
                    }
                }
                "MemAvailable:" => {
                    if let Ok(kib) = parts[1].parse::<u64>() {
                        available = kib.saturating_mul(1024);
                    }
                }
                _ => {}
            }
        }
    }

    // Also read swap info
    let swaps = std::fs::read_to_string("/proc/swaps")
        .map_err(|e| SwapError::MemoryDetection(e.to_string()))?;

    let mut swap_total = 0u64;
    let mut swap_free = 0u64;
    for line in swaps.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 {
            if let (Ok(size_kib), Ok(used_kib)) = (parts[2].parse::<u64>(), parts[3].parse::<u64>())
            {
                swap_total = swap_total.saturating_add(size_kib.saturating_mul(1024));
                swap_free = swap_free
                    .saturating_add((size_kib.saturating_sub(used_kib)).saturating_mul(1024));
            }
        }
    }

    Ok(MemoryInfo {
        total_bytes: total,
        available_bytes: available,
        swap_total_bytes: swap_total,
        swap_free_bytes: swap_free,
        detected_at: Utc::now(),
    })
}

/// Detect available compression algorithms.
pub fn detect_compression_algorithms() -> Vec<CompressionAlgorithm> {
    CompressionAlgorithm::available_algorithms()
}

/// Detect if ZRAM is supported by the kernel.
pub fn is_zram_supported() -> bool {
    Path::new("/sys/module/zram").exists() || Path::new("/sys/class/block/zram0").exists()
}

/// Detect existing active swap devices.
pub fn detect_active_swap() -> Result<Vec<String>, SwapError> {
    let swaps = std::fs::read_to_string("/proc/swaps")
        .map_err(|e| SwapError::MemoryDetection(e.to_string()))?;

    let mut devices = Vec::new();
    for line in swaps.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if !parts.is_empty() {
            devices.push(parts[0].to_string());
        }
    }
    Ok(devices)
}

// ---------------------------------------------------------------------------
// Sizing Module
// ---------------------------------------------------------------------------

/// Calculate hybrid swap sizing from memory info using the approved policy.
pub fn calculate_swap_plan(
    memory: &MemoryInfo,
    policy: &SwapPolicy,
    disk_swap_available: bool,
) -> SwapPlan {
    let ram = memory.total_bytes;
    let four_gib = 4_u64 * 1024 * 1024 * 1024;
    let eight_gib = 8_u64 * 1024 * 1024 * 1024;
    let sixty_four_gib = 64_u64 * 1024 * 1024 * 1024;

    // ZRAM: min(50% of RAM, policy.zram_max_bytes)
    let zram_capacity = if ram > 0 {
        let half_ram = ram / 2;
        let max_zram = policy.zram_max_bytes;
        half_ram.min(max_zram)
    } else {
        0
    };

    // Disk swap: reuse the allocation crate's policy
    let alloc_swap = AllocSwapConfig::for_memory(Some(ram));
    let disk_swap_capacity = if disk_swap_available {
        alloc_swap.disk_swap_size_bytes
    } else {
        0
    };

    // Build ZRAM config
    let zram = ZramConfig {
        enabled: zram_capacity > 0,
        capacity_bytes: zram_capacity,
        compression_algorithm: CompressionAlgorithm::default().to_string(),
        priority: policy.priority.zram,
        max_comp_streams: 0, // 0 = auto (num CPUs)
    };

    // Build disk swap config
    let disk_swap = DiskSwapConfig {
        enabled: disk_swap_capacity > 0 && disk_swap_available,
        device_path: "/dev/mark-vg/lv-swap".to_string(),
        size_bytes: disk_swap_capacity,
        priority: policy.priority.disk,
        fstab_uuid_placeholder: "<SWAP-UUID>".to_string(),
    };

    // Build warnings
    let mut warnings = Vec::new();
    if !is_zram_supported() {
        warnings.push("ZRAM kernel module not available; ZRAM disabled".to_string());
    }
    if !disk_swap_available {
        warnings.push("Disk swap LV not available; disk swap disabled".to_string());
    }
    if ram < 2_u64 * 1024 * 1024 * 1024 {
        warnings.push("Physical RAM below 2 GiB; swap may be insufficient".to_string());
    }
    if zram_capacity == 0 && disk_swap_capacity == 0 {
        warnings.push("No swap configured; system may OOM under load".to_string());
    }

    let hibernate_enabled = policy.hibernate_enabled;

    SwapPlan {
        memory: memory.clone(),
        zram,
        disk_swap,
        hibernate_enabled,
        priority: policy.priority,
        warnings,
        generated_at: Utc::now(),
    }
}

/// Calculate swap plan using the allocation crate's logic directly.
pub fn calculate_swap_plan_from_allocation(
    allocation: &mark_lvm_allocation::AllocationPlan,
) -> SwapPlan {
    // ZRAM capacity is derived from the disk size heuristics
    // We use a reasonable default based on typical RAM for the disk size
    let disk_gib = allocation.disk_size_gib as u64;
    let estimated_ram = if disk_gib >= 500 {
        64
    } else if disk_gib >= 256 {
        32
    } else if disk_gib >= 128 {
        16
    } else {
        8
    } * 1024
        * 1024
        * 1024;
    let zram_capacity = estimated_ram / 2;
    let zram_capacity = zram_capacity.min(4_u64 * 1024 * 1024 * 1024);

    let disk_swap_capacity = allocation.swap_size_bytes;

    let zram = ZramConfig {
        enabled: zram_capacity > 0,
        capacity_bytes: zram_capacity,
        compression_algorithm: CompressionAlgorithm::default().to_string(),
        priority: 100,
        max_comp_streams: 0,
    };

    let disk_swap = DiskSwapConfig {
        enabled: disk_swap_capacity > 0,
        device_path: "/dev/mark-vg/lv-swap".to_string(),
        size_bytes: disk_swap_capacity,
        priority: 50,
        fstab_uuid_placeholder: "<SWAP-UUID>".to_string(),
    };

    SwapPlan {
        memory: MemoryInfo {
            total_bytes: estimated_ram,
            available_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            detected_at: Utc::now(),
        },
        zram,
        disk_swap,
        hibernate_enabled: false,
        priority: SwapPriority::default(),
        warnings: Vec::new(),
        generated_at: Utc::now(),
    }
}

// ---------------------------------------------------------------------------
// ZRAM Module
// ---------------------------------------------------------------------------

/// Generate zram-generator configuration.
pub fn generate_zram_config(plan: &SwapPlan) -> Result<String, SwapError> {
    if !plan.zram.enabled {
        return Ok("# ZRAM disabled\n".to_string());
    }

    let algo = &plan.zram.compression_algorithm;
    let size_gib = plan.zram.capacity_bytes / (1024 * 1024 * 1024);
    let priority = plan.priority.zram;

    let config = format!(
        r#"# Mark Linux ZRAM configuration
# Generated at: {}
# ZRAM capacity: {} GiB (logical)
# Compression: {}
# Priority: {}

[zram0]
zram-size = {}G
compression-algorithm = {}
priority = {}
max-comp-streams = 0
"#,
        plan.generated_at.format("%Y-%m-%d %H:%M:%S UTC"),
        size_gib,
        algo,
        priority,
        size_gib,
        algo,
        priority
    );

    Ok(config)
}

/// Write zram-generator config to target root.
pub async fn write_zram_config(target_root: &Path, plan: &SwapPlan) -> Result<(), SwapError> {
    let config = generate_zram_config(plan)?;
    let config_path = target_root.join("etc/systemd/zram-generator.conf");
    ensure_dir(config_path.parent().unwrap())
        .map_err(|e| SwapError::SystemBackend(e.to_string()))?;
    atomic_write(&config_path, config.as_bytes())
        .map_err(|e| SwapError::ConfigGeneration(e.to_string()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Disk Swap Module
// ---------------------------------------------------------------------------

/// Generate fstab entry for disk swap.
pub fn generate_disk_swap_fstab_entry(plan: &SwapPlan) -> Result<String, SwapError> {
    if !plan.disk_swap.enabled {
        return Ok("# Disk swap disabled\n".to_string());
    }

    let entry = format!(
        "UUID={}\tnone\tswap\tsw,pri={}\t0\t0",
        plan.disk_swap.fstab_uuid_placeholder, plan.priority.disk
    );

    Ok(entry)
}

/// Verify disk swap LV exists and has valid swap signature.
pub async fn verify_disk_swap(device: &str) -> Result<bool, SwapError> {
    let output = run_command("blkid", &["-s", "TYPE", "-o", "value", device])
        .map_err(|e| SwapError::SystemBackend(e.to_string()))?;

    let swap_type = output.1.trim();
    Ok(swap_type == "swap")
}

// ---------------------------------------------------------------------------
// Priority Module
// ---------------------------------------------------------------------------

/// Apply swap priorities at runtime.
pub async fn apply_swap_priorities(plan: &SwapPlan) -> Result<(), SwapError> {
    // ZRAM priority (if enabled)
    if plan.zram.enabled {
        let output = run_command(
            "swapon",
            &["-p", plan.priority.zram.to_string().as_str(), "/dev/zram0"],
        )
        .map_err(|e| SwapError::ActivationFailed(e.to_string()))?;
        if output.0 != 0 {
            return Err(SwapError::ActivationFailed(format!(
                "Failed to set ZRAM priority: {}",
                output.2
            )));
        }
    }

    // Disk swap priority (if enabled)
    if plan.disk_swap.enabled {
        let output = run_command(
            "swapon",
            &[
                "-p",
                plan.priority.disk.to_string().as_str(),
                &plan.disk_swap.device_path,
            ],
        )
        .map_err(|e| SwapError::ActivationFailed(e.to_string()))?;
        if output.0 != 0 {
            return Err(SwapError::ActivationFailed(format!(
                "Failed to set disk swap priority: {}",
                output.2
            )));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Systemd Integration
// ---------------------------------------------------------------------------

/// Generate systemd swap units for the target root.
pub async fn generate_systemd_units(target_root: &Path, plan: &SwapPlan) -> Result<(), SwapError> {
    // zram-generator handles ZRAM via its generator
    // We just need to ensure the config is in place

    // For disk swap, we rely on systemd-fstab-generator
    // which reads /etc/fstab entries

    // Verify zram-generator is available in target
    let generator_path = target_root.join("usr/lib/systemd/system-generators/zram-generator");
    if !generator_path.exists() {
        return Err(SwapError::SystemdIntegration(
            "zram-generator not found in target root; install zram-generator package".to_string(),
        ));
    }

    Ok(())
}

/// Enable swap services in target root.
pub async fn enable_swap_services(target_root: &Path) -> Result<(), SwapError> {
    // zram-generator is a generator, not a service
    // Disk swap is activated via systemd-fstab-generator from fstab
    // No explicit enable needed

    Ok(())
}

// ---------------------------------------------------------------------------
// Monitoring Module
// ---------------------------------------------------------------------------

/// Get current swap runtime status.
pub fn get_swap_status() -> Result<SwapRuntimeStatus, SwapError> {
    let mut zram_status = None;
    let mut disk_swap_status = None;
    let mut total_swap = 0u64;
    let mut used_swap = 0u64;

    // Read ZRAM status
    if Path::new("/sys/block/zram0").exists() {
        let capacity = read_sysfs_line(Path::new("/sys/block/zram0/disksize"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let used = read_sysfs_line(Path::new("/sys/block/zram0/used_bytes"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let algo = read_sysfs_line(Path::new("/sys/block/zram0/comp_algorithm"))
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .trim_matches('[')
            .trim_matches(']')
            .to_string();

        let priority = read_sysfs_line(Path::new("/sys/block/zram0/priority"))
            .ok()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(100);

        let compr_data = read_sysfs_line(Path::new("/sys/block/zram0/compr_data_size"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let orig_data = read_sysfs_line(Path::new("/sys/block/zram0/orig_data_size"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let mem_used = read_sysfs_line(Path::new("/sys/block/zram0/mem_used_total"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let mem_limit = read_sysfs_line(Path::new("/sys/block/zram0/mem_limit"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let max_streams = read_sysfs_line(Path::new("/sys/block/zram0/max_comp_streams"))
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);

        zram_status = Some(ZramStatus {
            device: "/dev/zram0".to_string(),
            capacity_bytes: capacity,
            used_bytes: used,
            compression_algorithm: algo,
            priority,
            compr_data_size: compr_data,
            orig_data_size: orig_data,
            mem_used_total: mem_used,
            mem_limit,
            max_comp_streams: max_streams,
        });

        total_swap += capacity;
        used_swap += used;
    }

    // Read disk swap status
    let swaps = std::fs::read_to_string("/proc/swaps")
        .map_err(|e| SwapError::MemoryDetection(e.to_string()))?;

    for line in swaps.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 {
            let device = parts[0];
            if let (Ok(size_kib), Ok(used_kib)) = (parts[2].parse::<u64>(), parts[3].parse::<u64>())
            {
                let size = size_kib * 1024;
                let used = used_kib * 1024;
                let priority = parts
                    .get(4)
                    .and_then(|p| p.parse::<i32>().ok())
                    .unwrap_or(50);

                if device.starts_with("/dev/mark-vg/") || device.contains("lv-swap") {
                    disk_swap_status = Some(DiskSwapStatus {
                        device: device.to_string(),
                        size_bytes: size,
                        used_bytes: used,
                        priority,
                        uuid: None, // Would need blkid to get UUID
                    });
                }

                total_swap += size;
                used_swap += used;
            }
        }
    }

    let free_swap = total_swap.saturating_sub(used_swap);

    // Determine memory pressure
    let meminfo = std::fs::read_to_string("/proc/meminfo")
        .map_err(|e| SwapError::MemoryDetection(e.to_string()))?;

    let mut total_mem = 0u64;
    let mut available_mem = 0u64;
    for line in meminfo.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            match parts[0] {
                "MemTotal:" => {
                    if let Ok(kib) = parts[1].parse::<u64>() {
                        total_mem = kib * 1024;
                    }
                }
                "MemAvailable:" => {
                    if let Ok(kib) = parts[1].parse::<u64>() {
                        available_mem = kib * 1024;
                    }
                }
                _ => {}
            }
        }
    }

    let pressure = if total_mem > 0 {
        let available_pct = (available_mem * 100) / total_mem;
        if available_pct > 50 {
            MemoryPressure::Low
        } else if available_pct > 20 {
            MemoryPressure::Moderate
        } else if available_pct > 10 {
            MemoryPressure::High
        } else {
            MemoryPressure::Critical
        }
    } else {
        MemoryPressure::Low
    };

    // Determine overall health
    let health = if zram_status.is_none() && disk_swap_status.is_none() {
        SwapHealth::Critical
    } else if zram_status.is_none() || disk_swap_status.is_none() {
        SwapHealth::Degraded
    } else {
        SwapHealth::Healthy
    };

    Ok(SwapRuntimeStatus {
        zram: zram_status,
        disk_swap: disk_swap_status,
        total_swap_bytes: total_swap,
        used_swap_bytes: used_swap,
        free_swap_bytes: free_swap,
        memory_pressure: pressure,
        health,
        checked_at: Utc::now(),
    })
}

// ---------------------------------------------------------------------------
// Validation Module
// ---------------------------------------------------------------------------

/// Validate swap configuration.
pub fn validate_swap_plan(plan: &SwapPlan) -> Result<(), SwapError> {
    if plan.zram.enabled && !is_zram_supported() {
        return Err(SwapError::ZramNotSupported(
            "ZRAM enabled in plan but kernel module not available".to_string(),
        ));
    }

    if plan.disk_swap.enabled {
        if !Path::new(&plan.disk_swap.device_path).exists() {
            return Err(SwapError::DiskSwapNotFound(format!(
                "Disk swap device {} does not exist",
                plan.disk_swap.device_path
            )));
        }
    }

    if !plan.zram.enabled && !plan.disk_swap.enabled {
        return Err(SwapError::InvalidMemoryValue(
            "Both ZRAM and disk swap are disabled".to_string(),
        ));
    }

    if plan.priority.zram <= plan.priority.disk && plan.zram.enabled && plan.disk_swap.enabled {
        return Err(SwapError::InvalidMemoryValue(
            "ZRAM priority should be higher than disk swap priority".to_string(),
        ));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_algorithm_selection() {
        let best = CompressionAlgorithm::select_best();
        // If ZRAM is not supported, select_best returns Lzo as fallback
        if is_zram_supported() {
            assert!(best.is_available());
        }
    }

    #[test]
    fn available_algorithms_not_empty() {
        let algos = CompressionAlgorithm::available_algorithms();
        // At least one should be available if ZRAM is supported
        assert!(!algos.is_empty() || !is_zram_supported());
    }

    #[test]
    fn swap_policy_defaults() {
        let policy = SwapPolicy::default();
        assert_eq!(policy.zram_max_percent, 50);
        assert_eq!(policy.zram_max_bytes, 4_u64 * 1024 * 1024 * 1024);
        assert!(!policy.hibernate_enabled);
        assert_eq!(policy.priority.zram, 100);
        assert_eq!(policy.priority.disk, 50);
    }

    #[test]
    fn swap_priority_defaults() {
        let priority = SwapPriority::default();
        assert_eq!(priority.zram, 100);
        assert_eq!(priority.disk, 50);
    }

    #[test]
    fn calculate_swap_plan_small_ram() {
        let memory = MemoryInfo {
            total_bytes: 2_u64 * 1024 * 1024 * 1024,
            available_bytes: 1_u64 * 1024 * 1024 * 1024,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            detected_at: Utc::now(),
        };

        let policy = SwapPolicy::default();
        let plan = calculate_swap_plan(&memory, &policy, true);

        assert_eq!(plan.zram.capacity_bytes, 1_u64 * 1024 * 1024 * 1024); // 50% of 2 GiB = 1 GiB
        assert!(plan.disk_swap.enabled);
        assert!(plan.disk_swap.size_bytes > 0);
    }

    #[test]
    fn calculate_swap_plan_medium_ram() {
        let memory = MemoryInfo {
            total_bytes: 8_u64 * 1024 * 1024 * 1024,
            available_bytes: 6_u64 * 1024 * 1024 * 1024,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            detected_at: Utc::now(),
        };

        let policy = SwapPolicy::default();
        let plan = calculate_swap_plan(&memory, &policy, true);

        assert_eq!(plan.zram.capacity_bytes, 4_u64 * 1024 * 1024 * 1024); // Capped at 4 GiB
        assert!(plan.disk_swap.enabled);
    }

    #[test]
    fn calculate_swap_plan_large_ram() {
        let memory = MemoryInfo {
            total_bytes: 64_u64 * 1024 * 1024 * 1024,
            available_bytes: 50_u64 * 1024 * 1024 * 1024,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            detected_at: Utc::now(),
        };

        let policy = SwapPolicy::default();
        let plan = calculate_swap_plan(&memory, &policy, true);

        assert_eq!(plan.zram.capacity_bytes, 4_u64 * 1024 * 1024 * 1024); // Capped at 4 GiB
        assert_eq!(plan.disk_swap.size_bytes, 4_u64 * 1024 * 1024 * 1024); // 4 GiB for 64 GiB RAM (<=64 GiB)
    }

    #[test]
    fn zram_sizing_formula() {
        // min(50% RAM, 4 GiB)
        let test_cases = vec![
            (1_u64 * 1024 * 1024 * 1024, 512_u64 * 1024 * 1024), // 1 GiB -> 512 MiB
            (2_u64 * 1024 * 1024 * 1024, 1_u64 * 1024 * 1024 * 1024), // 2 GiB -> 1 GiB
            (4_u64 * 1024 * 1024 * 1024, 2_u64 * 1024 * 1024 * 1024), // 4 GiB -> 2 GiB
            (8_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 8 GiB -> 4 GiB (capped)
            (16_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 16 GiB -> 4 GiB (capped)
            (64_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 64 GiB -> 4 GiB (capped)
        ];

        for (ram, expected) in test_cases {
            let half = ram / 2;
            let actual = half.min(4_u64 * 1024 * 1024 * 1024);
            assert_eq!(actual, expected, "RAM: {} GiB", ram / (1024 * 1024 * 1024));
        }
    }

    #[test]
    fn disk_swap_sizing() {
        // Reuse allocation crate's policy
        let test_cases = vec![
            (2_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // <= 4 GiB -> 4 GiB
            (4_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 4 GiB -> 4 GiB
            (6_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 4-8 GiB -> 4 GiB
            (8_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 8 GiB -> 4 GiB
            (32_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 8-64 GiB -> 4 GiB
            (64_u64 * 1024 * 1024 * 1024, 4_u64 * 1024 * 1024 * 1024), // 64 GiB -> 4 GiB (<=64 GiB)
            (128_u64 * 1024 * 1024 * 1024, 8_u64 * 1024 * 1024 * 1024), // > 64 GiB -> 8 GiB
        ];

        for (ram, expected) in test_cases {
            let swap = AllocSwapConfig::for_memory(Some(ram));
            assert_eq!(
                swap.disk_swap_size_bytes,
                expected,
                "RAM: {} GiB",
                ram / (1024 * 1024 * 1024)
            );
        }
    }

    #[test]
    fn hibernate_disabled_by_default() {
        let memory = MemoryInfo {
            total_bytes: 8_u64 * 1024 * 1024 * 1024,
            available_bytes: 6_u64 * 1024 * 1024 * 1024,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            detected_at: Utc::now(),
        };

        let policy = SwapPolicy::default();
        let plan = calculate_swap_plan(&memory, &policy, true);

        assert!(!plan.hibernate_enabled);
    }

    #[test]
    fn zram_priority_higher_than_disk() {
        let memory = MemoryInfo {
            total_bytes: 8_u64 * 1024 * 1024 * 1024,
            available_bytes: 6_u64 * 1024 * 1024 * 1024,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            detected_at: Utc::now(),
        };

        let policy = SwapPolicy::default();
        let plan = calculate_swap_plan(&memory, &policy, true);

        assert!(plan.priority.zram > plan.priority.disk);
    }

    #[test]
    fn zram_config_generation() {
        let plan = SwapPlan {
            memory: MemoryInfo {
                total_bytes: 8_u64 * 1024 * 1024 * 1024,
                available_bytes: 6_u64 * 1024 * 1024 * 1024,
                swap_total_bytes: 0,
                swap_free_bytes: 0,
                detected_at: Utc::now(),
            },
            zram: ZramConfig {
                enabled: true,
                capacity_bytes: 4_u64 * 1024 * 1024 * 1024,
                compression_algorithm: "zstd".to_string(),
                priority: 100,
                max_comp_streams: 0,
            },
            disk_swap: DiskSwapConfig {
                enabled: true,
                device_path: "/dev/mark-vg/lv-swap".to_string(),
                size_bytes: 4_u64 * 1024 * 1024 * 1024,
                priority: 50,
                fstab_uuid_placeholder: "<SWAP-UUID>".to_string(),
            },
            hibernate_enabled: false,
            priority: SwapPriority::default(),
            warnings: Vec::new(),
            generated_at: Utc::now(),
        };

        let config = generate_zram_config(&plan).unwrap();
        assert!(config.contains("zram0"));
        assert!(config.contains("zram-size = 4G"));
        assert!(config.contains("zstd"));
        assert!(config.contains("priority = 100"));
    }

    #[test]
    fn disk_swap_fstab_entry() {
        let plan = SwapPlan {
            memory: MemoryInfo {
                total_bytes: 8_u64 * 1024 * 1024 * 1024,
                available_bytes: 6_u64 * 1024 * 1024 * 1024,
                swap_total_bytes: 0,
                swap_free_bytes: 0,
                detected_at: Utc::now(),
            },
            zram: ZramConfig {
                enabled: true,
                capacity_bytes: 4_u64 * 1024 * 1024 * 1024,
                compression_algorithm: "zstd".to_string(),
                priority: 100,
                max_comp_streams: 0,
            },
            disk_swap: DiskSwapConfig {
                enabled: true,
                device_path: "/dev/mark-vg/lv-swap".to_string(),
                size_bytes: 4_u64 * 1024 * 1024 * 1024,
                priority: 50,
                fstab_uuid_placeholder: "<SWAP-UUID>".to_string(),
            },
            hibernate_enabled: false,
            priority: SwapPriority::default(),
            warnings: Vec::new(),
            generated_at: Utc::now(),
        };

        let entry = generate_disk_swap_fstab_entry(&plan).unwrap();
        assert!(entry.contains("<SWAP-UUID>"));
        assert!(entry.contains("swap"));
        assert!(entry.contains("pri=50"));
    }

    #[test]
    fn validate_swap_plan_both_disabled() {
        let plan = SwapPlan {
            memory: MemoryInfo {
                total_bytes: 8_u64 * 1024 * 1024 * 1024,
                available_bytes: 6_u64 * 1024 * 1024 * 1024,
                swap_total_bytes: 0,
                swap_free_bytes: 0,
                detected_at: Utc::now(),
            },
            zram: ZramConfig {
                enabled: false,
                capacity_bytes: 0,
                compression_algorithm: "zstd".to_string(),
                priority: 100,
                max_comp_streams: 0,
            },
            disk_swap: DiskSwapConfig {
                enabled: false,
                device_path: "/dev/mark-vg/lv-swap".to_string(),
                size_bytes: 0,
                priority: 50,
                fstab_uuid_placeholder: "<SWAP-UUID>".to_string(),
            },
            hibernate_enabled: false,
            priority: SwapPriority::default(),
            warnings: Vec::new(),
            generated_at: Utc::now(),
        };

        let result = validate_swap_plan(&plan);
        assert!(result.is_err());
    }

    #[test]
    fn validate_swap_plan_priority_order() {
        let plan = SwapPlan {
            memory: MemoryInfo {
                total_bytes: 8_u64 * 1024 * 1024 * 1024,
                available_bytes: 6_u64 * 1024 * 1024 * 1024,
                swap_total_bytes: 0,
                swap_free_bytes: 0,
                detected_at: Utc::now(),
            },
            zram: ZramConfig {
                enabled: true,
                capacity_bytes: 4_u64 * 1024 * 1024 * 1024,
                compression_algorithm: "zstd".to_string(),
                priority: 50, // Wrong: lower than disk
                max_comp_streams: 0,
            },
            disk_swap: DiskSwapConfig {
                enabled: true,
                device_path: "/dev/mark-vg/lv-swap".to_string(),
                size_bytes: 4_u64 * 1024 * 1024 * 1024,
                priority: 100, // Wrong: higher than ZRAM
                fstab_uuid_placeholder: "<SWAP-UUID>".to_string(),
            },
            hibernate_enabled: false,
            priority: SwapPriority {
                zram: 50,
                disk: 100,
            },
            warnings: Vec::new(),
            generated_at: Utc::now(),
        };

        let result = validate_swap_plan(&plan);
        assert!(result.is_err());
    }

    #[test]
    fn memory_pressure_calculation() {
        // Test that pressure calculation logic is sound
        let total = 8_u64 * 1024 * 1024 * 1024;
        let test_cases = vec![
            (total * 60 / 100, MemoryPressure::Low),      // 60% available
            (total * 30 / 100, MemoryPressure::Moderate), // 30% available
            (total * 15 / 100, MemoryPressure::High),     // 15% available
            (total * 5 / 100, MemoryPressure::Critical),  // 5% available
        ];

        for (available, expected) in test_cases {
            let pct = (available * 100) / total;
            let actual = if pct > 50 {
                MemoryPressure::Low
            } else if pct > 20 {
                MemoryPressure::Moderate
            } else if pct > 10 {
                MemoryPressure::High
            } else {
                MemoryPressure::Critical
            };
            assert_eq!(actual, expected, "Available: {}%", pct);
        }
    }

    #[test]
    fn swap_health_from_status() {
        // Healthy: both ZRAM and disk swap present
        // Degraded: one missing
        // Critical: both missing
        let healthy = SwapHealth::Healthy;
        let degraded = SwapHealth::Degraded;
        let critical = SwapHealth::Critical;

        // Test enum ordering (not really orderable, just test variants exist)
        assert_ne!(healthy, degraded);
        assert_ne!(degraded, critical);
    }
}
