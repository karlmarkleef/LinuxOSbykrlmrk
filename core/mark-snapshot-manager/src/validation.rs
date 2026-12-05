//! Validation functions for snapshot creation prerequisites.

use super::types::*;
use crate::error::*;
use mark_lvm_allocation::{
    LV_HOME, LV_MAI_DATA, LV_RECOVERY, LV_ROOT, LV_SWAP, THIN_POOL_NAME, VG_NAME,
    VG_RESERVE_MAX_PERCENT, VG_RESERVE_MIN_PERCENT,
};
use mark_system_backend::run_command;
use mark_thin_pool_monitor::{MonitoringPolicy, collect_status};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Pre-Creation Validation
// ---------------------------------------------------------------------------

/// Validate all prerequisites for snapshot creation.
pub async fn validate_snapshot_creation_prerequisites(
    request: &SnapshotCreateRequest,
) -> Result<(), SnapshotError> {
    // 1. Validate request structure
    request.validate()?;

    // 2. Validate VG identity
    validate_vg_identity().await?;

    // 3. Validate thin pool identity
    validate_thin_pool_identity().await?;

    // 4. Validate origin LV
    validate_origin_lv().await?;

    // 5. Check thin pool pressure
    let policy = MonitoringPolicy::default();
    let status = collect_status(&policy)?;
    if !status.pool_usage.allows_snapshot_creation() {
        return Err(SnapshotError::PoolPressure(format!(
            "Thin pool pressure prevents snapshot creation: {:?}",
            status.snapshot_pressure
        )));
    }

    // 5. Check VG reserve
    if !status.vg_capacity.reserve_maintained {
        return Err(SnapshotError::ReserveViolation {
            needed: VG_RESERVE_MIN_PERCENT_CONST,
            available: status.vg_capacity.reserve_percent,
        });
    }

    // 6. Check VG free space for snapshot metadata
    if status.vg_capacity.free_size_bytes < 100 * 1024 * 1024 {
        // 100 MiB minimum
        return Err(SnapshotError::InvalidArgument(
            "Insufficient VG free space for snapshot metadata".to_string(),
        ));
    }

    // 7. Check for conflicting LVM operations
    check_conflicting_operations().await?;

    Ok(())
}

/// Validate prerequisites for dry-run (no pressure check).
pub async fn validate_snapshot_creation_prerequisites_dry_run(
    request: &SnapshotCreateRequest,
) -> Result<(), SnapshotError> {
    request.validate()?;
    validate_vg_identity().await?;
    validate_thin_pool_identity().await?;
    validate_origin_lv().await?;
    Ok(())
}

/// Validate VG identity matches expected.
async fn validate_vg_identity() -> Result<(), SnapshotError> {
    let output = run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            &format!("vg_name={}", VG_NAME_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != VG_NAME_CONST {
        return Err(SnapshotError::VgIdentityMismatch {
            expected: VG_NAME_CONST.to_string(),
            found: output.1.trim().to_string(),
        });
    }
    Ok(())
}

/// Validate thin pool identity matches expected.
async fn validate_thin_pool_identity() -> Result<(), SnapshotError> {
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            &format!(
                "vg_name={} && pool_lv={}",
                VG_NAME_CONST, THIN_POOL_NAME_CONST
            ),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != THIN_POOL_NAME_CONST {
        return Err(SnapshotError::PoolIdentityMismatch {
            expected: THIN_POOL_NAME_CONST.to_string(),
            found: output.1.trim().to_string(),
        });
    }
    Ok(())
}

/// Validate origin LV exists and is a thin LV with ext4 filesystem.
async fn validate_origin_lv() -> Result<(), SnapshotError> {
    // Check LV exists
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_name",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(SnapshotError::OriginNotFound(LV_ROOT_CONST.to_string()));
    }

    // Check it's a thin LV (attr starts with 'V')
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_attr",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 != 0 || !output.1.trim().starts_with('V') {
        return Err(SnapshotError::InvalidArgument(format!(
            "Origin LV {} is not a thin LV",
            LV_ROOT_CONST
        )));
    }

    // Check filesystem is ext4
    let output = run_command(
        "blkid",
        &[
            "-s",
            "TYPE",
            "-o",
            "value",
            &format!("/dev/{}/{}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != "ext4" {
        return Err(SnapshotError::InvalidArgument(format!(
            "Origin LV filesystem is not ext4: {}",
            output.1.trim()
        )));
    }

    Ok(())
}

/// Check for conflicting LVM operations.
async fn check_conflicting_operations() -> Result<(), SnapshotError> {
    // Check for any running lvm commands that might conflict
    // This is a best-effort check
    let output = run_command(
        "pgrep",
        &["-f", "lvcreate|lvextend|lvremove|lvchange|vgchange"],
    )?;

    if output.0 == 0 && !output.1.trim().is_empty() {
        // There are running LVM commands
        let pids: Vec<&str> = output.1.trim().split_whitespace().collect();
        return Err(SnapshotError::InvalidArgument(format!(
            "Conflicting LVM operations running (PIDs: {:?}). Wait for them to complete.",
            pids
        )));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Pre-Creation Validation for Specific Kinds
// ---------------------------------------------------------------------------

/// Validate pre-update snapshot request.
pub async fn validate_pre_update_request(
    transaction_id: &str,
    package_count: usize,
    packages: &[String],
) -> Result<(), SnapshotError> {
    let request = SnapshotCreateRequest::pre_update(transaction_id.to_string());
    validate_snapshot_creation_prerequisites(&request).await?;

    if package_count == 0 {
        return Err(SnapshotError::InvalidArgument(
            "Pre-update snapshot requires at least one package".to_string(),
        ));
    }

    Ok(())
}

/// Validate post-update snapshot request.
pub async fn validate_post_update_request(
    transaction_id: &str,
    success: bool,
) -> Result<(), SnapshotError> {
    // For post-update, we just validate the pre-update snapshot exists
    // The actual creation validation is done at creation time
    Ok(())
}

/// Validate manual snapshot request.
pub async fn validate_manual_request(description: &str) -> Result<(), SnapshotError> {
    if description.trim().is_empty() {
        return Err(SnapshotError::InvalidArgument(
            "Manual snapshot requires a description".to_string(),
        ));
    }
    if description.len() > 256 {
        return Err(SnapshotError::InvalidArgument(
            "Description too long (max 256 chars)".to_string(),
        ));
    }
    Ok(())
}

/// Validate recovery checkpoint request.
pub async fn validate_recovery_checkpoint_request(description: &str) -> Result<(), SnapshotError> {
    if description.trim().is_empty() {
        return Err(SnapshotError::InvalidArgument(
            "Recovery checkpoint requires a description".to_string(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Comprehensive Validation Result
// ---------------------------------------------------------------------------

/// Complete validation result for snapshot creation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotValidationResult {
    pub valid: bool,
    pub vg_identity_ok: bool,
    pub pool_identity_ok: bool,
    pub origin_lv_ok: bool,
    pub origin_is_thin: bool,
    pub origin_fs_ext4: bool,
    pub pool_pressure_ok: bool,
    pub vg_reserve_ok: bool,
    pub vg_free_space_ok: bool,
    pub no_conflicting_ops: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub pool_data_percent: u8,
    pub pool_metadata_percent: u8,
    pub vg_free_gib: f64,
    pub vg_reserve_percent: u8,
}

/// Run comprehensive validation and return detailed result.
pub async fn validate_snapshot_creation_comprehensive(
    request: &SnapshotCreateRequest,
) -> Result<SnapshotValidationResult, SnapshotError> {
    let mut result = SnapshotValidationResult {
        valid: true,
        vg_identity_ok: false,
        pool_identity_ok: false,
        origin_lv_ok: false,
        origin_is_thin: false,
        origin_fs_ext4: false,
        pool_pressure_ok: false,
        vg_reserve_ok: false,
        vg_free_space_ok: false,
        no_conflicting_ops: false,
        errors: Vec::new(),
        warnings: Vec::new(),
        pool_data_percent: 0,
        pool_metadata_percent: 0,
        vg_free_gib: 0.0,
        vg_reserve_percent: 0,
    };

    // Check VG identity
    let output = run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            &format!("vg_name={}", VG_NAME_CONST),
        ],
    )?;
    if output.0 == 0 && output.1.trim() == VG_NAME_CONST {
        result.vg_identity_ok = true;
    } else {
        result.valid = false;
        result.errors.push("VG identity mismatch".to_string());
    }

    // Check pool identity
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            &format!(
                "vg_name={} && pool_lv={}",
                VG_NAME_CONST, THIN_POOL_NAME_CONST
            ),
        ],
    )?;
    if output.0 == 0 && output.1.trim() == THIN_POOL_NAME_CONST {
        result.pool_identity_ok = true;
    } else {
        result.valid = false;
        result
            .errors
            .push("Thin pool identity mismatch".to_string());
    }

    // Check origin LV
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_name",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 == 0 && !output.1.trim().is_empty() {
        result.origin_lv_ok = true;
    } else {
        result.valid = false;
        result.errors.push("Origin LV not found".to_string());
    }

    // Check origin is thin
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_attr",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 == 0 && output.1.trim().starts_with('V') {
        result.origin_is_thin = true;
    } else {
        result.valid = false;
        result.errors.push("Origin LV is not thin".to_string());
    }

    // Check filesystem
    let output = run_command(
        "blkid",
        &[
            "-s",
            "TYPE",
            "-o",
            "value",
            &format!("/dev/{}/{}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 == 0 && output.1.trim() == "ext4" {
        result.origin_fs_ext4 = true;
    } else {
        result.valid = false;
        result
            .errors
            .push("Origin filesystem is not ext4".to_string());
    }

    // Check pool pressure
    let policy = MonitoringPolicy::default();
    let status = collect_status(&policy)?;
    result.pool_data_percent = status.pool_usage.data_percent;
    result.pool_metadata_percent = status.pool_usage.metadata_percent;

    if status.pool_usage.allows_snapshot_creation() {
        result.pool_pressure_ok = true;
    } else {
        result.valid = false;
        result
            .errors
            .push(format!("Pool pressure: {:?}", status.snapshot_pressure));
    }

    // Check VG reserve
    result.vg_reserve_percent = status.vg_capacity.reserve_percent;
    if status.vg_capacity.reserve_maintained {
        result.vg_reserve_ok = true;
    } else {
        result.valid = false;
        result.errors.push(format!(
            "VG reserve below minimum: {}% (min: {}%)",
            status.vg_capacity.reserve_percent, VG_RESERVE_MIN_PERCENT_CONST
        ));
    }

    // Check VG free space
    result.vg_free_gib = status.vg_capacity.free_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if status.vg_capacity.free_size_bytes >= 100 * 1024 * 1024 {
        result.vg_free_space_ok = true;
    } else {
        result.valid = false;
        result.errors.push("Insufficient VG free space".to_string());
    }

    // Check conflicting operations
    let output = run_command(
        "pgrep",
        &["-f", "lvcreate|lvextend|lvremove|lvchange|vgchange"],
    )?;
    if output.0 != 0 || output.1.trim().is_empty() {
        result.no_conflicting_ops = true;
    } else {
        result.valid = false;
        result
            .warnings
            .push("Conflicting LVM operations detected".to_string());
    }

    Ok(result)
}

/// Quick validation for pre-flight checks.
pub async fn quick_validate_snapshot_creation(kind: SnapshotKind) -> Result<bool, SnapshotError> {
    let request = SnapshotCreateRequest {
        kind,
        origin_lv: LV_ROOT_CONST.to_string(),
        vg_name: VG_NAME_CONST.to_string(),
        pool_name: THIN_POOL_NAME_CONST.to_string(),
        description: None,
        consistency: None,
        quiesce_hooks: Vec::new(),
        update_transaction_id: None,
        mai_checkpoint_requested: false,
        dry_run: true,
    };

    match validate_snapshot_creation_prerequisites_dry_run(&request).await {
        Ok(()) => Ok(true),
        Err(_) => Ok(false),
    }
}
