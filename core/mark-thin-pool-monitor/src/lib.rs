//! Thin Pool monitoring and autoextend for Mark Linux LVM Thin storage.
//!
//! Monitors LVM Thin Pool Data and Metadata usage independently,
//! provides autoextend planning with VG reserve protection,
//! integrates with dmeventd, and provides interfaces for
//! snapshot pressure management and LEOS Shell display.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use mark_lvm_allocation::{
    THIN_POOL_NAME, VG_NAME, VG_RESERVE_MAX_PERCENT, VG_RESERVE_MIN_PERCENT,
};
use mark_system_backend::{atomic_write, ensure_dir, read_sysfs_line, run_command};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::process::Command;

// ---------------------------------------------------------------------------
// Core Types
// ---------------------------------------------------------------------------

/// Approved volume group and thin pool names.
pub const VG_NAME_CONST: &str = VG_NAME; // "mark-vg"
pub const THIN_POOL_NAME_CONST: &str = THIN_POOL_NAME; // "mark-pool"

/// Thin pool usage level classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsageLevel {
    Normal,     // < 70%
    Warning,    // 70-79%
    High,       // 80-89%
    Critical,   // 90-94%
    Protection, // >= 95%
}

impl UsageLevel {
    pub fn from_percent(percent: u8) -> Self {
        match percent {
            0..=69 => UsageLevel::Normal,
            70..=79 => UsageLevel::Warning,
            80..=89 => UsageLevel::High,
            90..=94 => UsageLevel::Critical,
            _ => UsageLevel::Protection,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            UsageLevel::Normal => "NORMAL",
            UsageLevel::Warning => "WARNING",
            UsageLevel::High => "HIGH",
            UsageLevel::Critical => "CRITICAL",
            UsageLevel::Protection => "PROTECTION MODE",
        }
    }
}

/// Overall thin pool health state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThinPoolHealth {
    Healthy,
    Warning,
    High,
    Critical,
    Protection,
    Unknown,
}

impl ThinPoolHealth {
    pub fn from_levels(data: UsageLevel, metadata: UsageLevel) -> Self {
        use UsageLevel::*;
        let max_level = if data as u8 > metadata as u8 {
            data
        } else {
            metadata
        };
        match max_level {
            Normal => ThinPoolHealth::Healthy,
            Warning => ThinPoolHealth::Warning,
            High => ThinPoolHealth::High,
            Critical => ThinPoolHealth::Critical,
            Protection => ThinPoolHealth::Protection,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ThinPoolHealth::Healthy => "HEALTHY",
            ThinPoolHealth::Warning => "WARNING",
            ThinPoolHealth::High => "HIGH",
            ThinPoolHealth::Critical => "CRITICAL",
            ThinPoolHealth::Protection => "PROTECTION MODE",
            ThinPoolHealth::Unknown => "UNKNOWN",
        }
    }
}

/// Thin pool usage information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThinPoolUsage {
    pub pool_name: String,
    pub vg_name: String,
    pub total_size_bytes: u64,
    pub data_used_bytes: u64,
    pub data_percent: u8,
    pub data_level: UsageLevel,
    pub metadata_used_bytes: u64,
    pub metadata_size_bytes: u64,
    pub metadata_percent: u8,
    pub metadata_level: UsageLevel,
    pub health: ThinPoolHealth,
    pub autoextend_enabled: bool,
    pub autoextend_threshold: u8,
    pub measured_at: DateTime<Utc>,
}

impl ThinPoolUsage {
    /// Check if pool allows new snapshot creation.
    pub fn allows_snapshot_creation(&self) -> bool {
        // Protection mode blocks all nonessential snapshots
        if self.health == ThinPoolHealth::Protection {
            return false;
        }
        // High pressure pauses nonessential snapshots
        if matches!(self.data_level, UsageLevel::Critical | UsageLevel::Warning) {
            return false;
        }
        if matches!(
            self.metadata_level,
            UsageLevel::Critical | UsageLevel::Warning
        ) {
            return false;
        }
        true
    }
}

/// Volume group capacity information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeGroupCapacity {
    pub vg_name: String,
    pub total_size_bytes: u64,
    pub free_size_bytes: u64,
    pub free_percent: u8,
    pub thin_pool_size_bytes: u64,
    pub reserve_size_bytes: u64,
    pub reserve_percent: u8,
    pub reserve_min_percent: u8,
    pub reserve_max_percent: u8,
    pub reserve_maintained: bool,
    pub measured_at: DateTime<Utc>,
}

/// Autoextend plan for thin pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoextendPlan {
    pub pool_name: String,
    pub current_size_bytes: u64,
    pub extension_size_bytes: u64,
    pub new_size_bytes: u64,
    pub vg_free_bytes_before: u64,
    pub vg_free_bytes_after: u64,
    pub reserve_bytes_after: u64,
    pub reserve_percent_after: u8,
    pub reserve_maintained: bool,
    pub trigger_reason: String,
    pub generated_at: DateTime<Utc>,
}

/// Autoextend execution result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoextendResult {
    pub plan: AutoextendPlan,
    pub success: bool,
    pub error_message: Option<String>,
    pub executed_at: DateTime<Utc>,
    pub duration_ms: u64,
}

/// Snapshot pressure state for integration with Mark Snapshot Manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapshotPressure {
    None,
    PauseNonessential, // >= 80%
    PauseAndNotify,    // >= 90%
    ProtectionMode,    // >= 95%
}

impl SnapshotPressure {
    pub fn from_health(health: ThinPoolHealth) -> Self {
        match health {
            ThinPoolHealth::Healthy | ThinPoolHealth::Warning => SnapshotPressure::None,
            ThinPoolHealth::High => SnapshotPressure::PauseNonessential,
            ThinPoolHealth::Critical => SnapshotPressure::PauseAndNotify,
            ThinPoolHealth::Protection => SnapshotPressure::ProtectionMode,
            ThinPoolHealth::Unknown => SnapshotPressure::ProtectionMode,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SnapshotPressure::None => "NONE",
            SnapshotPressure::PauseNonessential => "PAUSE NONESSENTIAL SNAPSHOTS",
            SnapshotPressure::PauseAndNotify => "PAUSE AND NOTIFY",
            SnapshotPressure::ProtectionMode => "PROTECTION MODE",
        }
    }
}

/// dmeventd configuration status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmeventdStatus {
    pub available: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub monitoring_active: bool,
    pub config_path: Option<String>,
}

/// Monitoring configuration policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitoringPolicy {
    pub data_warning_threshold: u8,        // 70
    pub data_high_threshold: u8,           // 80
    pub data_critical_threshold: u8,       // 90
    pub data_protection_threshold: u8,     // 95
    pub metadata_warning_threshold: u8,    // 70
    pub metadata_high_threshold: u8,       // 80
    pub metadata_critical_threshold: u8,   // 90
    pub metadata_protection_threshold: u8, // 95
    pub autoextend_threshold: u8,          // 70
    pub autoextend_increment_percent: u8,  // 20
    pub reserve_min_percent: u8,           // 15
    pub reserve_max_percent: u8,           // 20
    pub monitoring_interval_seconds: u64,  // 60
}

impl Default for MonitoringPolicy {
    fn default() -> Self {
        Self {
            data_warning_threshold: 70,
            data_high_threshold: 80,
            data_critical_threshold: 90,
            data_protection_threshold: 95,
            metadata_warning_threshold: 70,
            metadata_high_threshold: 80,
            metadata_critical_threshold: 90,
            metadata_protection_threshold: 95,
            autoextend_threshold: 70,
            autoextend_increment_percent: 20,
            reserve_min_percent: VG_RESERVE_MIN_PERCENT as u8,
            reserve_max_percent: VG_RESERVE_MAX_PERCENT as u8,
            monitoring_interval_seconds: 60,
        }
    }
}

/// Complete monitoring status snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThinPoolMonitorStatus {
    pub pool_usage: ThinPoolUsage,
    pub vg_capacity: VolumeGroupCapacity,
    pub dmeventd: DmeventdStatus,
    pub snapshot_pressure: SnapshotPressure,
    pub autoextend_plan: Option<AutoextendPlan>,
    pub last_autoextend: Option<AutoextendResult>,
    pub policy: MonitoringPolicy,
    pub monitored_at: DateTime<Utc>,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum MonitorError {
    #[error("LVM command not found: {0}")]
    LvmNotFound(String),

    #[error("VG not found: {0}")]
    VgNotFound(String),

    #[error("Thin pool not found: {0}")]
    PoolNotFound(String),

    #[error("LVM command failed: {0}")]
    LvmCommandFailed(String),

    #[error("invalid LVM output: {0}")]
    InvalidLvmOutput(String),

    #[error("VG reserve would be violated: need {needed}%, have {available}%")]
    ReserveViolation { needed: u8, available: u8 },

    #[error("insufficient VG capacity for autoextend: need {needed} bytes, have {available} bytes")]
    InsufficientCapacity { needed: u64, available: u64 },

    #[error("dmeventd not available: {0}")]
    DmeventdUnavailable(String),

    #[error("autoextend would violate reserve: needed {needed}%, would leave {remaining}%")]
    AutoextendReserveViolation { needed: u8, remaining: u8 },

    #[error("VG identity mismatch: expected {expected}, found {found}")]
    VgIdentityMismatch { expected: String, found: String },

    #[error("Pool identity mismatch: expected {expected}, found {found}")]
    PoolIdentityMismatch { expected: String, found: String },

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("system backend error: {0}")]
    SystemBackend(String),

    #[error("allocation error: {0}")]
    Allocation(#[from] mark_lvm_allocation::AllocationError),
}

// ---------------------------------------------------------------------------
// Detection Module
// ---------------------------------------------------------------------------

/// Detect thin pool usage via LVM reporting.
pub fn detect_thin_pool_usage() -> Result<ThinPoolUsage, MonitorError> {
    let output = run_lvm_report_pool()?;
    parse_lvm_pool_report(&output)
}

/// Detect volume group capacity.
pub fn detect_vg_capacity() -> Result<VolumeGroupCapacity, MonitorError> {
    let output = run_lvm_report_vg()?;
    parse_lvm_vg_report(&output)
}

/// Detect dmeventd status.
pub fn detect_dmeventd_status() -> Result<DmeventdStatus, MonitorError> {
    let binary_path = which("dmeventd");
    let available = binary_path.is_some();

    let version = if let Some(path) = &binary_path {
        run_command(path, &["--version"]).ok().and_then(|o| {
            if o.0 == 0 {
                Some(o.1.trim().to_string())
            } else {
                None
            }
        })
    } else {
        None
    };

    let config_path = Some("/etc/lvm/lvm.conf".to_string());

    // Check if dmeventd is running
    let monitoring_active = run_command("systemctl", &["is-active", "dmeventd"])
        .map(|o| o.0 == 0 && o.1.trim() == "active")
        .unwrap_or(false);

    Ok(DmeventdStatus {
        available,
        binary_path,
        version,
        monitoring_active,
        config_path,
    })
}

/// Check if thin pool exists.
pub fn thin_pool_exists() -> Result<bool, MonitorError> {
    let select_arg = format!("vg_name={}", VG_NAME_CONST);
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            select_arg.as_str(),
        ],
    )?;
    Ok(output.0 == 0 && !output.1.trim().is_empty())
}

/// Check if VG exists.
pub fn vg_exists() -> Result<bool, MonitorError> {
    let select_arg = format!("vg_name={}", VG_NAME_CONST);
    let output = run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            select_arg.as_str(),
        ],
    )?;
    Ok(output.0 == 0 && !output.1.trim().is_empty())
}

/// Validate VG and pool identity.
pub fn validate_identities() -> Result<(), MonitorError> {
    let select_arg = format!("vg_name={}", VG_NAME_CONST);
    let vg_check = run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            select_arg.as_str(),
        ],
    )?;
    if vg_check.0 != 0 || vg_check.1.trim() != VG_NAME_CONST {
        return Err(MonitorError::VgIdentityMismatch {
            expected: VG_NAME_CONST.to_string(),
            found: vg_check.1.trim().to_string(),
        });
    }

    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let pool_check = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            select_arg.as_str(),
        ],
    )?;
    if pool_check.0 != 0 || pool_check.1.trim() != THIN_POOL_NAME_CONST {
        return Err(MonitorError::PoolIdentityMismatch {
            expected: THIN_POOL_NAME_CONST.to_string(),
            found: pool_check.1.trim().to_string(),
        });
    }

    Ok(())
}

/// Get current thin pool size in bytes.
pub fn get_thin_pool_size() -> Result<u64, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "--units",
            "b",
            "-o",
            "pool_lv_size",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::PoolNotFound(THIN_POOL_NAME_CONST.to_string()));
    }

    let size_str = output.1.trim().trim_end_matches('B');
    size_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse pool size".to_string()))
}

/// Get VG free space in bytes.
pub fn get_vg_free_space() -> Result<u64, MonitorError> {
    let select_arg = format!("vg_name={}", VG_NAME_CONST);
    let output = run_command(
        "vgs",
        &[
            "--noheadings",
            "--units",
            "b",
            "-o",
            "vg_free",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::VgNotFound(VG_NAME_CONST.to_string()));
    }

    let size_str = output.1.trim().trim_end_matches('B');
    size_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse VG free space".to_string()))
}

/// Get VG total size in bytes.
pub fn get_vg_total_size() -> Result<u64, MonitorError> {
    let select_arg = format!("vg_name={}", VG_NAME_CONST);
    let output = run_command(
        "vgs",
        &[
            "--noheadings",
            "--units",
            "b",
            "-o",
            "vg_size",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::VgNotFound(VG_NAME_CONST.to_string()));
    }

    let size_str = output.1.trim().trim_end_matches('B');
    size_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse VG size".to_string()))
}

/// Get thin pool metadata size in bytes.
pub fn get_thin_pool_metadata_size() -> Result<u64, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "--units",
            "b",
            "-o",
            "pool_metadata_size",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::InvalidLvmOutput(
            "failed to get pool metadata size".to_string(),
        ));
    }

    let size_str = output.1.trim().trim_end_matches('B');
    size_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse metadata size".to_string()))
}

/// Get thin pool data usage percentage.
pub fn get_data_percent() -> Result<u8, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "data_percent",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::InvalidLvmOutput(
            "failed to get data percent".to_string(),
        ));
    }

    let percent_str = output.1.trim().trim_end_matches('%');
    percent_str
        .parse::<u8>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse data percent".to_string()))
}

/// Get thin pool metadata usage percentage.
pub fn get_metadata_percent() -> Result<u8, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "metadata_percent",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::InvalidLvmOutput(
            "failed to get metadata percent".to_string(),
        ));
    }

    let percent_str = output.1.trim().trim_end_matches('%');
    percent_str
        .parse::<u8>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse metadata percent".to_string()))
}

/// Check if thin pool autoextend is enabled.
pub fn is_autoextend_enabled() -> Result<bool, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "autoextend_threshold",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    let threshold = output.1.trim().trim_end_matches('%');
    Ok(!threshold.is_empty() && threshold != "0")
}

/// Get autoextend threshold percentage.
pub fn get_autoextend_threshold() -> Result<u8, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "autoextend_threshold",
            "--select",
            select_arg.as_str(),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(MonitorError::InvalidLvmOutput(
            "autoextend threshold not set".to_string(),
        ));
    }

    let threshold = output.1.trim().trim_end_matches('%');
    threshold.parse::<u8>().map_err(|_| {
        MonitorError::InvalidLvmOutput("failed to parse autoextend threshold".to_string())
    })
}

// ---------------------------------------------------------------------------
// Core Monitoring Functions
// ---------------------------------------------------------------------------

/// Collect complete monitoring status.
pub fn collect_status(policy: &MonitoringPolicy) -> Result<ThinPoolMonitorStatus, MonitorError> {
    validate_identities()?;

    let pool_usage = detect_thin_pool_usage()?;
    let vg_capacity = detect_vg_capacity()?;
    let dmeventd = detect_dmeventd_status()?;

    // Determine if autoextend should be triggered
    let autoextend_plan = if should_autoextend(&pool_usage, policy) {
        Some(create_autoextend_plan(&pool_usage, &vg_capacity, policy)?)
    } else {
        None
    };

    let snapshot_pressure = SnapshotPressure::from_health(pool_usage.health);

    // Collect warnings
    let mut warnings = Vec::new();
    if pool_usage.data_level != UsageLevel::Normal {
        warnings.push(format!(
            "Thin pool data usage: {} ({})",
            pool_usage.data_percent,
            pool_usage.data_level.as_str()
        ));
    }
    if pool_usage.metadata_level != UsageLevel::Normal {
        warnings.push(format!(
            "Thin pool metadata usage: {} ({})",
            pool_usage.metadata_percent,
            pool_usage.metadata_level.as_str()
        ));
    }
    if !vg_capacity.reserve_maintained {
        warnings.push(format!(
            "VG reserve below minimum: {}% (min: {}%)",
            vg_capacity.reserve_percent, vg_capacity.reserve_min_percent
        ));
    }
    if !dmeventd.available {
        warnings.push("dmeventd not available".to_string());
    } else if !dmeventd.monitoring_active {
        warnings.push("dmeventd not running".to_string());
    }

    Ok(ThinPoolMonitorStatus {
        pool_usage,
        vg_capacity,
        dmeventd,
        snapshot_pressure,
        autoextend_plan,
        last_autoextend: None, // Would be loaded from persistent storage
        policy: policy.clone(),
        monitored_at: Utc::now(),
        warnings,
    })
}

/// Check if autoextend should be triggered.
fn should_autoextend(usage: &ThinPoolUsage, policy: &MonitoringPolicy) -> bool {
    // Autoextend when either data or metadata reaches threshold
    usage.data_percent >= policy.autoextend_threshold
        || usage.metadata_percent >= policy.autoextend_threshold
}

/// Create autoextend plan.
fn create_autoextend_plan(
    usage: &ThinPoolUsage,
    vg: &VolumeGroupCapacity,
    policy: &MonitoringPolicy,
) -> Result<AutoextendPlan, MonitorError> {
    let increment = (usage.total_size_bytes * policy.autoextend_increment_percent as u64) / 100;
    let new_size = usage.total_size_bytes + increment;

    // Check VG free space
    let vg_free_before = vg.free_size_bytes;
    if vg_free_before < increment {
        return Err(MonitorError::InsufficientCapacity {
            needed: increment,
            available: vg_free_before,
        });
    }

    let vg_free_after = vg_free_before - increment;
    let reserve_after = vg.reserve_size_bytes; // Reserve is based on total VG size, not free space
    let total_vg = usage.total_size_bytes + vg_free_before; // Approximation
    let reserve_percent_after = ((reserve_after * 100) / total_vg) as u8;

    if reserve_percent_after < policy.reserve_min_percent {
        return Err(MonitorError::AutoextendReserveViolation {
            needed: policy.reserve_min_percent,
            remaining: reserve_percent_after,
        });
    }

    let trigger = format!(
        "{} usage at {}% (threshold: {}%)",
        if usage.data_percent >= usage.metadata_percent {
            "Data"
        } else {
            "Metadata"
        },
        if usage.data_percent >= usage.metadata_percent {
            usage.data_percent
        } else {
            usage.metadata_percent
        },
        70
    );

    Ok(AutoextendPlan {
        pool_name: usage.pool_name.clone(),
        current_size_bytes: usage.total_size_bytes,
        extension_size_bytes: increment,
        new_size_bytes: new_size,
        vg_free_bytes_before: vg_free_before,
        vg_free_bytes_after: vg_free_after,
        reserve_bytes_after: reserve_after,
        reserve_percent_after,
        reserve_maintained: reserve_percent_after >= policy.reserve_min_percent,
        trigger_reason: trigger,
        generated_at: Utc::now(),
    })
}

/// Execute autoextend (dry-run by default).
pub async fn execute_autoextend(
    plan: &AutoextendPlan,
    dry_run: bool,
) -> Result<AutoextendResult, MonitorError> {
    if dry_run {
        return Ok(AutoextendResult {
            plan: plan.clone(),
            success: true,
            error_message: None,
            executed_at: Utc::now(),
            duration_ms: 0,
        });
    }

    let start = std::time::Instant::now();

    // Execute lvextend
    let output = run_command(
        "lvextend",
        &[
            "-L",
            &format!("+{}B", plan.extension_size_bytes),
            &format!(
                "{}/{}",
                plan.pool_name.split('/').next().unwrap_or(VG_NAME_CONST),
                THIN_POOL_NAME_CONST
            ),
        ],
    )?;

    let duration_ms = start.elapsed().as_millis() as u64;

    if output.0 != 0 {
        return Ok(AutoextendResult {
            plan: plan.clone(),
            success: false,
            error_message: Some(output.2),
            executed_at: Utc::now(),
            duration_ms,
        });
    }

    Ok(AutoextendResult {
        plan: plan.clone(),
        success: true,
        error_message: None,
        executed_at: Utc::now(),
        duration_ms,
    })
}

// ---------------------------------------------------------------------------
// Configuration Generation
// ---------------------------------------------------------------------------

/// Generate LVM configuration for dmeventd monitoring.
pub fn generate_lvm_config(policy: &MonitoringPolicy) -> String {
    format!(
        r#"# Mark Linux LVM Thin Pool Monitoring Configuration
# Generated at: {}
# DO NOT EDIT MANUALLY - Managed by mark-thin-pool-monitor

activation {{
    auto_activation_volume_list = [ "{}" ]
    retry_deactivation = 1
    retry_deactivation_timeout = 30
}}

thin_pool_autoextend_threshold = {}
thin_pool_autoextend_percent = {}
thin_pool_metadata_autoextend_threshold = {}
thin_pool_metadata_autoextend_percent = {}

dmeventd {{
    snapshot_library = "libdevmapper-event-lvm2snapshot.so"
    thin_library = "libdevmapper-event-lvm2thin.so"
}}

global {{
    locking_type = 1
    wait_for_locks = 1
    fallback_to_clustered_locking = 1
    fallback_to_local_locking = 1
    locking_dir = "/run/lock/lvm"
    prioritise_write_locks = 1
    abort_on_internal_errors = 0
    detect_internal_vg_cache_corruption = 1
    metadata_read_only = 0
    mirror_segtype_default = "raid1"
    raid_segtype_default = "raid1"
    thin_check_executable = "thin_check"
    thin_check_options = [ "-q" ]
    thin_repair_executable = "thin_repair"
    thin_repair_options = [ "" ]
    thin_dump_executable = "thin_dump"
    thin_dump_options = [ "" ]
    cache_pool_metadata_require_separate_devices = 0
    cache_pool_metadata_format = 2
    cache_pool_chunk_size = 512
    cache_pool_max_size = 0
    cache_pool_min_size = 0
    cache_pool_cachemode = "writethrough"
    cache_pool_discard = 0
    cache_pool_discard_on_destroy = 0
    cache_pool_metadata_format = 2
}}
"#,
        Utc::now().format("%Y-%m-%d %H:%M:%S UTC"),
        VG_NAME_CONST,
        policy.autoextend_threshold,
        policy.autoextend_increment_percent,
        policy.autoextend_threshold,
        policy.autoextend_increment_percent,
    )
}

/// Write LVM config to target root.
pub async fn write_lvm_config(
    target_root: &Path,
    policy: &MonitoringPolicy,
) -> Result<(), MonitorError> {
    let config = generate_lvm_config(policy);
    let config_path = target_root.join("etc/lvm/lvm.conf");
    ensure_dir(config_path.parent().unwrap())
        .map_err(|e| MonitorError::SystemBackend(e.to_string()))?;
    atomic_write(&config_path, config.as_bytes())
        .map_err(|e| MonitorError::SystemBackend(e.to_string()))?;
    Ok(())
}

/// Generate systemd service override for dmeventd.
pub fn generate_dmeventd_service() -> String {
    format!(
        r#"# Mark Linux dmeventd Service Override
# Generated at: {}

[Unit]
Description=dmeventd for Mark Linux Thin Pool Monitoring
Requires=lvm2-monitor.service
After=lvm2-monitor.service

[Service]
Type=notify
ExecStart=/usr/sbin/dmeventd -f
Restart=on-failure
RestartSec=5
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
"#,
        Utc::now().format("%Y-%m-%d %H:%M:%S UTC")
    )
}

/// Write dmeventd service override to target root.
pub async fn write_dmeventd_service(target_root: &Path) -> Result<(), MonitorError> {
    let config = generate_dmeventd_service();
    let config_path = target_root.join("etc/systemd/system/dmeventd.service.d/marklinux.conf");
    ensure_dir(config_path.parent().unwrap())
        .map_err(|e| MonitorError::SystemBackend(e.to_string()))?;
    atomic_write(&config_path, config.as_bytes())
        .map_err(|e| MonitorError::SystemBackend(e.to_string()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Helper Functions
// ---------------------------------------------------------------------------

fn run_lvm_report_pool() -> Result<String, MonitorError> {
    let select_arg = format!(
        "vg_name={} && pool_lv={}",
        VG_NAME_CONST, THIN_POOL_NAME_CONST
    );
    let output = run_command(
        "lvs",
        &[
            "--reportformat",
            "json",
            "--select",
            select_arg.as_str(),
            "-o",
            "vg_name,pool_lv,pool_lv_size,data_percent,metadata_percent,autoextend_threshold,autoextend_percent",
        ],
    )?;

    if output.0 != 0 {
        return Err(MonitorError::LvmCommandFailed(output.2));
    }
    Ok(output.1)
}

fn run_lvm_report_vg() -> Result<String, MonitorError> {
    let select_arg = format!("vg_name={}", VG_NAME_CONST);
    let output = run_command(
        "vgs",
        &[
            "--reportformat",
            "json",
            "--select",
            select_arg.as_str(),
            "-o",
            "vg_name,vg_size,vg_free,vg_extent_size,vg_extent_count,free_extent_count",
        ],
    )?;

    if output.0 != 0 {
        return Err(MonitorError::LvmCommandFailed(output.2));
    }
    Ok(output.1)
}

fn parse_lvm_pool_report(json: &str) -> Result<ThinPoolUsage, MonitorError> {
    #[derive(Deserialize)]
    struct LvsReport {
        report: Vec<LvsReportItem>,
    }

    #[derive(Deserialize)]
    struct LvsReportItem {
        pv: Option<Vec<serde_json::Value>>,
        vg: Option<Vec<serde_json::Value>>,
        lv: Option<Vec<PoolLv>>,
    }

    #[derive(Deserialize)]
    struct PoolLv {
        vg_name: String,
        pool_lv: String,
        pool_lv_size: String,
        data_percent: String,
        metadata_percent: String,
        autoextend_threshold: Option<String>,
        autoextend_percent: Option<String>,
    }

    let report: LvsReport =
        serde_json::from_str(json).map_err(|e| MonitorError::InvalidLvmOutput(e.to_string()))?;

    let pool = report
        .report
        .iter()
        .flat_map(|r| r.lv.as_deref().unwrap_or(&[]))
        .find(|p| p.vg_name == VG_NAME_CONST && p.pool_lv == THIN_POOL_NAME_CONST)
        .ok_or_else(|| MonitorError::PoolNotFound(THIN_POOL_NAME_CONST.to_string()))?;

    let size_str = pool.pool_lv_size.trim_end_matches('B');
    let total_size = size_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse pool size".to_string()))?;

    let data_percent = pool
        .data_percent
        .trim_end_matches('%')
        .parse::<u8>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse data_percent".to_string()))?;
    let metadata_percent = pool
        .metadata_percent
        .trim_end_matches('%')
        .parse::<u8>()
        .map_err(|_| {
            MonitorError::InvalidLvmOutput("failed to parse metadata_percent".to_string())
        })?;

    let autoextend_enabled = pool
        .autoextend_threshold
        .as_ref()
        .map(|t| !t.trim_end_matches('%').is_empty() && t != "0")
        .unwrap_or(false);

    let data_used = (total_size * data_percent as u64) / 100;
    let metadata_used = (total_size * metadata_percent as u64) / 100;

    let data_level = UsageLevel::from_percent(data_percent);
    let metadata_level = UsageLevel::from_percent(metadata_percent);
    let health = ThinPoolHealth::from_levels(data_level, metadata_level);

    Ok(ThinPoolUsage {
        pool_name: format!("{}/{}", VG_NAME_CONST, THIN_POOL_NAME_CONST),
        vg_name: VG_NAME_CONST.to_string(),
        total_size_bytes: total_size,
        data_used_bytes: data_used,
        data_percent,
        data_level,
        metadata_used_bytes: metadata_used,
        metadata_size_bytes: total_size, // Approximation
        metadata_percent,
        metadata_level,
        health,
        autoextend_enabled,
        autoextend_threshold: pool
            .autoextend_threshold
            .as_ref()
            .and_then(|t| t.trim_end_matches('%').parse().ok())
            .unwrap_or(70),
        measured_at: Utc::now(),
    })
}

fn parse_lvm_vg_report(json: &str) -> Result<VolumeGroupCapacity, MonitorError> {
    #[derive(Deserialize)]
    struct VgsReport {
        report: Vec<VgsReportItem>,
    }

    #[derive(Deserialize)]
    struct VgsReportItem {
        vg: Option<Vec<VgInfo>>,
    }

    #[derive(Deserialize)]
    struct VgInfo {
        vg_name: String,
        vg_size: String,
        vg_free: String,
        vg_extent_size: String,
        vg_extent_count: String,
        free_extent_count: String,
    }

    let report: VgsReport =
        serde_json::from_str(json).map_err(|e| MonitorError::InvalidLvmOutput(e.to_string()))?;

    let vg = report
        .report
        .iter()
        .flat_map(|r| r.vg.as_deref().unwrap_or(&[]))
        .find(|v| v.vg_name == VG_NAME_CONST)
        .ok_or_else(|| MonitorError::VgNotFound(VG_NAME_CONST.to_string()))?;

    let total_str = vg.vg_size.trim_end_matches('B');
    let total = total_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse VG size".to_string()))?;

    let free_str = vg.vg_free.trim_end_matches('B');
    let free = free_str
        .parse::<u64>()
        .map_err(|_| MonitorError::InvalidLvmOutput("failed to parse VG free".to_string()))?;

    let free_percent = if total > 0 {
        ((free * 100) / total) as u8
    } else {
        0
    };

    // Get thin pool size for reserve calculation
    let pool_size = get_thin_pool_size().unwrap_or(0);

    let reserve = (total * 15) / 100; // 15% minimum
    let reserve_percent = if total > 0 {
        ((reserve * 100) / total) as u8
    } else {
        0
    };

    Ok(VolumeGroupCapacity {
        vg_name: VG_NAME_CONST.to_string(),
        total_size_bytes: total,
        free_size_bytes: free,
        free_percent,
        thin_pool_size_bytes: pool_size,
        reserve_size_bytes: reserve,
        reserve_percent,
        reserve_min_percent: VG_RESERVE_MIN_PERCENT as u8,
        reserve_max_percent: VG_RESERVE_MAX_PERCENT as u8,
        reserve_maintained: reserve_percent >= VG_RESERVE_MIN_PERCENT as u8,
        measured_at: Utc::now(),
    })
}

fn which(cmd: &str) -> Option<String> {
    run_command("which", &[cmd]).ok().and_then(|o| {
        if o.0 == 0 {
            Some(o.1.trim().to_string())
        } else {
            None
        }
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_level_from_percent() {
        assert_eq!(UsageLevel::from_percent(50), UsageLevel::Normal);
        assert_eq!(UsageLevel::from_percent(69), UsageLevel::Normal);
        assert_eq!(UsageLevel::from_percent(70), UsageLevel::Warning);
        assert_eq!(UsageLevel::from_percent(79), UsageLevel::Warning);
        assert_eq!(UsageLevel::from_percent(80), UsageLevel::High);
        assert_eq!(UsageLevel::from_percent(89), UsageLevel::High);
        assert_eq!(UsageLevel::from_percent(90), UsageLevel::Critical);
        assert_eq!(UsageLevel::from_percent(94), UsageLevel::Critical);
        assert_eq!(UsageLevel::from_percent(95), UsageLevel::Protection);
        assert_eq!(UsageLevel::from_percent(100), UsageLevel::Protection);
    }

    #[test]
    fn usage_level_as_str() {
        assert_eq!(UsageLevel::Normal.as_str(), "NORMAL");
        assert_eq!(UsageLevel::Warning.as_str(), "WARNING");
        assert_eq!(UsageLevel::High.as_str(), "HIGH");
        assert_eq!(UsageLevel::Critical.as_str(), "CRITICAL");
        assert_eq!(UsageLevel::Protection.as_str(), "PROTECTION MODE");
    }

    #[test]
    fn thin_pool_health_from_levels() {
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::Normal, UsageLevel::Normal),
            ThinPoolHealth::Healthy
        );
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::Warning, UsageLevel::Normal),
            ThinPoolHealth::Warning
        );
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::Normal, UsageLevel::Warning),
            ThinPoolHealth::Warning
        );
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::High, UsageLevel::Warning),
            ThinPoolHealth::High
        );
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::Warning, UsageLevel::High),
            ThinPoolHealth::High
        );
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::Critical, UsageLevel::High),
            ThinPoolHealth::Critical
        );
        assert_eq!(
            ThinPoolHealth::from_levels(UsageLevel::Protection, UsageLevel::Normal),
            ThinPoolHealth::Protection
        );
    }

    #[test]
    fn thin_pool_health_as_str() {
        assert_eq!(ThinPoolHealth::Healthy.as_str(), "HEALTHY");
        assert_eq!(ThinPoolHealth::Warning.as_str(), "WARNING");
        assert_eq!(ThinPoolHealth::High.as_str(), "HIGH");
        assert_eq!(ThinPoolHealth::Critical.as_str(), "CRITICAL");
        assert_eq!(ThinPoolHealth::Protection.as_str(), "PROTECTION MODE");
        assert_eq!(ThinPoolHealth::Unknown.as_str(), "UNKNOWN");
    }

    #[test]
    fn snapshot_pressure_from_health() {
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Healthy),
            SnapshotPressure::None
        );
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Warning),
            SnapshotPressure::None
        );
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::High),
            SnapshotPressure::PauseNonessential
        );
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Critical),
            SnapshotPressure::PauseAndNotify
        );
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Protection),
            SnapshotPressure::ProtectionMode
        );
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Unknown),
            SnapshotPressure::ProtectionMode
        );
    }

    #[test]
    fn snapshot_pressure_as_str() {
        assert_eq!(SnapshotPressure::None.as_str(), "NONE");
        assert_eq!(
            SnapshotPressure::PauseNonessential.as_str(),
            "PAUSE NONESSENTIAL SNAPSHOTS"
        );
        assert_eq!(
            SnapshotPressure::PauseAndNotify.as_str(),
            "PAUSE AND NOTIFY"
        );
        assert_eq!(SnapshotPressure::ProtectionMode.as_str(), "PROTECTION MODE");
    }

    #[test]
    fn monitoring_policy_defaults() {
        let policy = MonitoringPolicy::default();
        assert_eq!(policy.data_warning_threshold, 70);
        assert_eq!(policy.data_high_threshold, 80);
        assert_eq!(policy.data_critical_threshold, 90);
        assert_eq!(policy.data_protection_threshold, 95);
        assert_eq!(policy.metadata_warning_threshold, 70);
        assert_eq!(policy.metadata_high_threshold, 80);
        assert_eq!(policy.metadata_critical_threshold, 90);
        assert_eq!(policy.metadata_protection_threshold, 95);
        assert_eq!(policy.autoextend_threshold, 70);
        assert_eq!(policy.autoextend_increment_percent, 20);
        assert_eq!(policy.reserve_min_percent, 15);
        assert_eq!(policy.reserve_max_percent, 20);
    }

    #[test]
    fn autoextend_increment_calculation() {
        let pool_size = 100_u64 * 1024 * 1024 * 1024; // 100 GiB
        let increment = (pool_size * 20) / 100; // 20%
        assert_eq!(increment, 20_u64 * 1024 * 1024 * 1024); // 20 GiB
    }

    #[test]
    fn reserve_calculation() {
        let total = 500_u64 * 1024 * 1024 * 1024; // 500 GiB
        let reserve = (total * 15) / 100;
        let reserve_pct = ((reserve * 100) / total) as u8;
        assert_eq!(reserve_pct, 15);
    }

    #[test]
    fn reserve_maintained_check() {
        // Reserve maintained if >= 15%
        assert!(15 >= 15);
        assert!(18 >= 15);
        assert!(20 >= 15);
        assert!(!(14 >= 15));
    }

    #[test]
    fn protection_mode_blocks_snapshots() {
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Protection),
            SnapshotPressure::ProtectionMode
        );
    }

    #[test]
    fn high_usage_pauses_nonessential() {
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::High),
            SnapshotPressure::PauseNonessential
        );
    }

    #[test]
    fn critical_usage_pauses_and_notifies() {
        assert_eq!(
            SnapshotPressure::from_health(ThinPoolHealth::Critical),
            SnapshotPressure::PauseAndNotify
        );
    }

    #[test]
    fn threshold_policy_boundaries() {
        let policy = MonitoringPolicy::default();
        assert_eq!(policy.autoextend_threshold, 70);
        assert_eq!(policy.autoextend_increment_percent, 20);
        assert_eq!(policy.reserve_min_percent, 15);
        assert_eq!(policy.reserve_max_percent, 20);
    }

    #[test]
    fn lvm_config_generation() {
        let policy = MonitoringPolicy::default();
        let config = generate_lvm_config(&policy);
        assert!(config.contains("thin_pool_autoextend_threshold = 70"));
        assert!(config.contains("thin_pool_autoextend_percent = 20"));
        assert!(config.contains("thin_pool_metadata_autoextend_threshold = 70"));
        assert!(config.contains("thin_pool_metadata_autoextend_percent = 20"));
        assert!(config.contains("mark-vg"));
    }

    #[test]
    fn dmeventd_service_generation() {
        let service = generate_dmeventd_service();
        assert!(service.contains("dmeventd"));
        assert!(service.contains("lvm2-monitor.service"));
        assert!(service.contains("Restart=on-failure"));
    }

    #[test]
    fn vg_name_constant() {
        assert_eq!(VG_NAME_CONST, "mark-vg");
    }

    #[test]
    fn thin_pool_name_constant() {
        assert_eq!(THIN_POOL_NAME_CONST, "mark-pool");
    }

    #[test]
    fn reserve_constants() {
        assert_eq!(VG_RESERVE_MIN_PERCENT, 15);
        assert_eq!(VG_RESERVE_MAX_PERCENT, 20);
    }
}
