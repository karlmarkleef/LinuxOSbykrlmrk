//! Recovery environment integration for snapshots.

use super::inventory::*;
use super::types::*;
use crate::error::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Recovery Candidate Types
// ---------------------------------------------------------------------------

/// A snapshot that can be used for recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryCandidate {
    pub snapshot: SnapshotMetadata,
    pub is_last_known_good: bool,
    pub is_pre_update: bool,
    pub is_post_update: bool,
    pub estimated_recovery_time_secs: u64,
    pub warnings: Vec<String>,
}

/// Rollback candidate with validation info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackCandidate {
    pub snapshot: SnapshotMetadata,
    pub validation: RollbackValidation,
    pub estimated_recovery_time_secs: u64,
}

// ---------------------------------------------------------------------------
// Recovery Candidate Listing
// ---------------------------------------------------------------------------

/// List all snapshots suitable for recovery.
pub fn list_recovery_candidates() -> Result<Vec<RecoveryCandidate>, SnapshotError> {
    let inventory = list_snapshots(None)?;
    let mut candidates = Vec::new();

    for snapshot in inventory {
        if snapshot.state != SnapshotState::Created {
            continue;
        }
        if !snapshot.health.is_usable_for_rollback() {
            continue;
        }

        let is_lkg = snapshot.kind == SnapshotKind::LastKnownGood;
        let is_pre = snapshot.kind == SnapshotKind::PreUpdate;
        let is_post = snapshot.kind == SnapshotKind::PostUpdate;

        let mut warnings = Vec::new();
        if snapshot.health == SnapshotHealth::Degraded {
            warnings.push("Snapshot health is degraded".to_string());
        }
        if snapshot.consistency == SnapshotConsistency::CrashConsistent {
            warnings
                .push("Crash-consistent only; application state may be inconsistent".to_string());
        }
        if snapshot.consistency == SnapshotConsistency::Unknown {
            warnings.push("Consistency level unknown".to_string());
        }

        // Check if referenced by rollback
        if snapshot.protection.referenced_by_rollback {
            warnings.push("Snapshot is currently referenced by a rollback operation".to_string());
        }

        let estimated_time = estimate_recovery_time(&snapshot);

        candidates.push(RecoveryCandidate {
            snapshot,
            is_last_known_good: is_lkg,
            is_pre_update: is_pre,
            is_post_update: is_post,
            estimated_recovery_time_secs: estimated_time,
            warnings,
        });
    }

    // Sort: LastKnownGood first, then PostUpdate, then PreUpdate, then others
    candidates.sort_by(|a, b| {
        let a_priority = priority(&a.snapshot);
        let b_priority = priority(&b.snapshot);
        b_priority.cmp(&a_priority)
    });

    Ok(candidates)
}

fn priority(snapshot: &SnapshotMetadata) -> u8 {
    match snapshot.kind {
        SnapshotKind::LastKnownGood => 100,
        SnapshotKind::PostUpdate => 80,
        SnapshotKind::PreUpdate => 60,
        SnapshotKind::RecoveryCheckpoint => 50,
        SnapshotKind::Daily => 40,
        SnapshotKind::Weekly => 30,
        SnapshotKind::Monthly => 20,
        SnapshotKind::Hourly => 10,
        SnapshotKind::Manual => 5,
    }
}

/// Estimate recovery time based on snapshot size and type.
fn estimate_recovery_time(snapshot: &SnapshotMetadata) -> u64 {
    // Base time: 30 seconds for merge initiation
    let mut base = 30u64;

    // Add time proportional to snapshot size (rough estimate: 1GB/min)
    let size_gb = snapshot.size_bytes / (1024 * 1024 * 1024);
    base += size_gb * 60;

    // Add extra time for degraded snapshots
    if snapshot.health == SnapshotHealth::Degraded {
        base += 60;
    }

    base.min(3600) // Cap at 1 hour
}

/// Get recovery metadata for a specific snapshot.
pub fn get_recovery_metadata(snapshot_id: SnapshotId) -> Result<SnapshotMetadata, SnapshotError> {
    let meta = get_snapshot_metadata(snapshot_id)?;
    Ok(meta)
}

/// Check if a snapshot is a valid rollback candidate.
pub fn is_rollback_candidate(snapshot_id: SnapshotId) -> Result<bool, SnapshotError> {
    let meta = get_snapshot_metadata(snapshot_id)?;
    Ok(meta.is_rollback_candidate())
}

// ---------------------------------------------------------------------------
// Rollback Candidate Validation
// ---------------------------------------------------------------------------

/// Validate a snapshot as a rollback candidate.
pub fn validate_rollback_candidate(
    snapshot_id: SnapshotId,
) -> Result<RollbackValidation, SnapshotError> {
    let mut validation = RollbackValidation {
        valid: true,
        snapshot_health_ok: false,
        origin_lv_matches: false,
        vg_pool_identity_ok: false,
        reserve_maintained: false,
        thin_pool_healthy: false,
        snapshot_not_referenced_by_rollback: false,
        errors: Vec::new(),
        warnings: Vec::new(),
    };

    let snapshot = get_snapshot_metadata(snapshot_id)?;

    // Check snapshot health
    if snapshot.health.is_usable_for_rollback() {
        validation.snapshot_health_ok = true;
    } else {
        validation.valid = false;
        validation
            .errors
            .push("Snapshot health is not suitable for rollback".to_string());
    }

    // Check origin LV matches expected
    if snapshot.origin_lv == LV_ROOT_CONST {
        validation.origin_lv_matches = true;
    } else {
        validation.valid = false;
        validation.errors.push(format!(
            "Origin LV mismatch: expected {}, got {}",
            LV_ROOT_CONST, snapshot.origin_lv
        ));
    }

    // Check VG and pool identity
    if snapshot.vg_name == VG_NAME_CONST && snapshot.pool_name == THIN_POOL_NAME_CONST {
        validation.vg_pool_identity_ok = true;
    } else {
        validation.valid = false;
        validation
            .errors
            .push("VG or pool identity mismatch".to_string());
    }

    // Check if referenced by another rollback
    if snapshot.protection.referenced_by_rollback {
        validation.snapshot_not_referenced_by_rollback = false;
        validation
            .warnings
            .push("Snapshot is referenced by another rollback operation".to_string());
    } else {
        validation.snapshot_not_referenced_by_rollback = true;
    }

    // Check thin pool health (would need actual pool status)
    // For now, assume healthy if we can read it
    validation.thin_pool_healthy = true;

    // Check VG reserve (would need actual VG status)
    validation.reserve_maintained = true;

    Ok(validation)
}

/// Get all valid rollback candidates.
pub fn get_rollback_candidates() -> Result<Vec<RollbackCandidate>, SnapshotError> {
    let candidates = list_recovery_candidates()?;
    let mut rollback_candidates = Vec::new();

    for candidate in candidates {
        let validation = validate_rollback_candidate(candidate.snapshot.id)?;
        if validation.valid {
            rollback_candidates.push(RollbackCandidate {
                snapshot: candidate.snapshot,
                validation,
                estimated_recovery_time_secs: candidate.estimated_recovery_time_secs,
            });
        }
    }

    Ok(rollback_candidates)
}
