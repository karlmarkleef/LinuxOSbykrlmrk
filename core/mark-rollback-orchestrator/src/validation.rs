//! Validation functions for rollback candidates and operations.

use super::error::RollbackError;
use chrono::{DateTime, Utc};
use mark_snapshot_manager::{
    RollbackCandidate, RollbackValidation, SnapshotConsistency, SnapshotHealth, SnapshotId,
    SnapshotKind, SnapshotMetadata, SnapshotState,
};
use mark_storage_backend::{AuthorizationToken, DeviceIdentity, run_command};
use mark_system_backend;
use mark_thin_pool_monitor::{MonitoringPolicy, ThinPoolHealth, collect_status};
use uuid::Uuid;

/// Result of rollback candidate validation.
#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub valid: bool,
    pub checks: ValidationChecks,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Individual validation checks.
#[derive(Debug, Clone, Default)]
pub struct ValidationChecks {
    pub snapshot_exists: bool,
    pub snapshot_healthy: bool,
    pub origin_lv_matches: bool,
    pub vg_identity_ok: bool,
    pub pool_identity_ok: bool,
    pub reserve_maintained: bool,
    pub thin_pool_healthy: bool,
    pub not_referenced_by_rollback: bool,
    pub authorization_valid: bool,
    pub filesystem_ext4: bool,
}

/// Validate a snapshot as a rollback candidate.
pub async fn validate_rollback_candidate(
    snapshot_id: SnapshotId,
) -> Result<ValidationResult, RollbackError> {
    let mut result = ValidationResult {
        valid: true,
        checks: ValidationChecks::default(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };

    // Get snapshot metadata
    let snapshot = get_snapshot_metadata(snapshot_id).await?;

    // 1. Check snapshot exists and is created
    result.checks.snapshot_exists = true;
    if snapshot.state != SnapshotState::Created {
        result.valid = false;
        result
            .errors
            .push("Snapshot is not in Created state".to_string());
    }

    // 2. Check snapshot health
    result.checks.snapshot_healthy = snapshot.health.is_usable_for_rollback();
    if !result.checks.snapshot_healthy {
        result.valid = false;
        result
            .errors
            .push("Snapshot health is not usable for rollback".to_string());
    }

    // 3. Check origin LV matches
    result.checks.origin_lv_matches = verify_origin_lv(&snapshot).await?;
    if !result.checks.origin_lv_matches {
        result.valid = false;
        result.errors.push("Origin LV does not match".to_string());
    }

    // 4. Check VG identity
    result.checks.vg_identity_ok = verify_vg_identity(&snapshot).await?;
    if !result.checks.vg_identity_ok {
        result.valid = false;
        result.errors.push("VG identity mismatch".to_string());
    }

    // 5. Check pool identity
    result.checks.pool_identity_ok = verify_pool_identity(&snapshot).await?;
    if !result.checks.pool_identity_ok {
        result.valid = false;
        result
            .errors
            .push("Thin pool identity mismatch".to_string());
    }

    // 6. Check VG reserve
    result.checks.reserve_maintained = check_vg_reserve().await?;
    if !result.checks.reserve_maintained {
        result.valid = false;
        result.errors.push("VG reserve not maintained".to_string());
    }

    // 7. Check thin pool health
    let pool_healthy = check_thin_pool_health().await?;
    result.checks.thin_pool_healthy = pool_healthy;
    if !pool_healthy {
        result.valid = false;
        result
            .errors
            .push("Thin pool health check failed".to_string());
    }

    // 8. Check not referenced by rollback
    result.checks.not_referenced_by_rollback = !snapshot.protection.referenced_by_rollback;
    if snapshot.protection.referenced_by_rollback {
        result.valid = false;
        result
            .errors
            .push("Snapshot is referenced by another rollback".to_string());
    }

    // 9. Check filesystem is ext4
    result.checks.filesystem_ext4 = verify_filesystem_ext4(&snapshot).await?;
    if !result.checks.filesystem_ext4 {
        result
            .warnings
            .push("Filesystem is not ext4, rollback may not be application-consistent".to_string());
    }

    Ok(result)
}

/// Convert ValidationResult to RollbackValidation for compatibility.
pub fn to_rollback_validation(result: &ValidationResult) -> RollbackValidation {
    RollbackValidation {
        valid: result.valid,
        snapshot_health_ok: result.checks.snapshot_healthy,
        origin_lv_matches: result.checks.origin_lv_matches,
        vg_pool_identity_ok: result.checks.vg_identity_ok && result.checks.pool_identity_ok,
        reserve_maintained: result.checks.reserve_maintained,
        thin_pool_healthy: result.checks.thin_pool_healthy,
        snapshot_not_referenced_by_rollback: result.checks.not_referenced_by_rollback,
        errors: result.errors.clone(),
        warnings: result.warnings.clone(),
    }
}

/// Get all valid rollback candidates.
pub async fn get_rollback_candidates() -> Result<Vec<RollbackCandidate>, RollbackError> {
    let validation_results = validate_all_snapshots().await?;
    let mut candidates = Vec::new();
    for r in validation_results.into_iter().filter(|r| r.valid) {
        let snapshot_id = r
            .checks
            .snapshot_exists
            .then_some(SnapshotId::new())
            .unwrap_or_default();
        let snapshot = get_snapshot_metadata(snapshot_id).await?;
        candidates.push(RollbackCandidate {
            snapshot,
            validation: to_rollback_validation(&r),
            estimated_recovery_time_secs: estimate_recovery_time(),
        });
    }
    Ok(candidates)
}

/// Validate all snapshots for rollback eligibility.
async fn validate_all_snapshots() -> Result<Vec<ValidationResult>, RollbackError> {
    let inventory = mark_snapshot_manager::get_snapshot_inventory(None)?;
    let mut results = Vec::new();

    for snapshot in inventory.snapshots {
        if snapshot.state == SnapshotState::Created {
            let result = validate_rollback_candidate(snapshot.id).await?;
            results.push(result);
        }
    }

    Ok(results)
}

/// Verify origin LV matches snapshot.
async fn verify_origin_lv(snapshot: &SnapshotMetadata) -> Result<bool, RollbackError> {
    // Check that the origin LV still exists and matches
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_name",
            "--select",
            &format!(
                "vg_name={} && lv_name={}",
                snapshot.vg_name, snapshot.origin_lv
            ),
        ],
    )?;
    Ok(output.0 == 0 && output.1.trim() == snapshot.origin_lv)
}

/// Verify VG identity.
async fn verify_vg_identity(snapshot: &SnapshotMetadata) -> Result<bool, RollbackError> {
    let output = mark_system_backend::run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            &format!("vg_name={}", snapshot.vg_name),
        ],
    )?;
    Ok(output.0 == 0 && output.1.trim() == snapshot.vg_name)
}

/// Verify thin pool identity.
async fn verify_pool_identity(snapshot: &SnapshotMetadata) -> Result<bool, RollbackError> {
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            &format!(
                "vg_name={} && pool_lv={}",
                snapshot.vg_name, snapshot.pool_name
            ),
        ],
    )?;
    Ok(output.0 == 0 && output.1.trim() == snapshot.pool_name)
}

/// Check VG reserve is maintained.
async fn check_vg_reserve() -> Result<bool, RollbackError> {
    let policy = MonitoringPolicy::default();
    let status = collect_status(&policy)?;
    Ok(status.vg_capacity.reserve_maintained)
}

/// Check thin pool health.
async fn check_thin_pool_health() -> Result<bool, RollbackError> {
    let policy = MonitoringPolicy::default();
    let status = collect_status(&policy)?;
    Ok(status.pool_usage.health != ThinPoolHealth::Protection
        && status.pool_usage.data_level != mark_thin_pool_monitor::UsageLevel::Critical
        && status.pool_usage.metadata_level != mark_thin_pool_monitor::UsageLevel::Critical)
}

/// Verify filesystem is ext4.
async fn verify_filesystem_ext4(snapshot: &SnapshotMetadata) -> Result<bool, RollbackError> {
    let output = mark_system_backend::run_command(
        "blkid",
        &[
            "-s",
            "TYPE",
            "-o",
            "value",
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.origin_lv),
        ],
    )?;
    Ok(output.0 == 0 && output.1.trim() == "ext4")
}

/// Get snapshot metadata.
async fn get_snapshot_metadata(snapshot_id: SnapshotId) -> Result<SnapshotMetadata, RollbackError> {
    mark_snapshot_manager::get_snapshot_metadata(snapshot_id)
        .map_err(|e| RollbackError::SnapshotValidation(e))
}

/// Estimate recovery time in seconds.
fn estimate_recovery_time() -> u64 {
    // Rough estimate: 30 seconds base + 10 seconds per GB
    60
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validation_result_default() {
        let result = ValidationResult {
            valid: true,
            checks: ValidationChecks::default(),
            errors: Vec::new(),
            warnings: Vec::new(),
        };
        assert!(result.valid);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_validation_checks_default() {
        let checks = ValidationChecks::default();
        assert!(!checks.snapshot_exists);
        assert!(!checks.snapshot_healthy);
        assert!(!checks.origin_lv_matches);
        assert!(!checks.vg_identity_ok);
        assert!(!checks.pool_identity_ok);
        assert!(!checks.reserve_maintained);
        assert!(!checks.thin_pool_healthy);
        assert!(!checks.not_referenced_by_rollback);
        assert!(!checks.authorization_valid);
        assert!(!checks.filesystem_ext4);
    }
}
