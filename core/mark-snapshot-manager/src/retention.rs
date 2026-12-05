//! Snapshot retention policy enforcement.

use super::inventory::*;
use super::metadata::*;
use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

// Re-export public types from types module
pub use crate::types::{RetentionPlan, SnapshotRetentionPolicy};

// ---------------------------------------------------------------------------
// Retention Policy Application
// ---------------------------------------------------------------------------

/// Apply retention policy to snapshots.
pub fn apply_retention_policy(
    inventory: &SnapshotInventory,
    policies: Option<Vec<SnapshotRetentionPolicy>>,
) -> Result<RetentionPlan, SnapshotError> {
    let policies = policies.unwrap_or_else(SnapshotRetentionPolicy::default_policies);
    let mut plan = RetentionPlan::new();

    // Group snapshots by kind
    let mut by_kind: HashMap<SnapshotKind, Vec<&SnapshotMetadata>> = HashMap::new();
    for snap in &inventory.snapshots {
        by_kind.entry(snap.kind).or_default().push(snap);
    }

    // Apply retention for each kind
    for policy in &policies {
        let snapshots = by_kind.get(&policy.kind).cloned().unwrap_or_default();
        let protected_count = snapshots.iter().filter(|s| s.is_protected()).count();
        let available_for_deletion = snapshots
            .iter()
            .filter(|s| !s.is_protected())
            .collect::<Vec<_>>();

        // Sort by creation time (oldest first)
        let mut sorted = available_for_deletion;
        sorted.sort_by_key(|s| s.created_at);

        let max_count = policy.max_count;
        let current_count = snapshots.len();
        let protected_count = protected_count;

        // Calculate how many can be deleted
        let deletable_count = current_count.saturating_sub(protected_count);
        let target_keep = max_count.saturating_sub(protected_count);
        let to_delete_count = deletable_count.saturating_sub(target_keep);

        for snap in sorted.iter().take(to_delete_count) {
            plan.snapshots_to_delete.push(snap.id);
            plan.total_bytes_to_reclaim =
                plan.total_bytes_to_reclaim.saturating_add(snap.size_bytes);
        }

        for snap in &snapshots {
            plan.snapshots_to_keep.push(snap.id);
        }

        if to_delete_count > 0 {
            plan.warnings.push(format!(
                "Retention policy for {:?}: will delete {} of {} snapshots (keeping {} protected)",
                policy.kind, to_delete_count, deletable_count, protected_count
            ));
        }
    }

    Ok(plan)
}

/// Apply retention policy and execute deletions (requires authorization).
pub async fn apply_retention_policy_with_execution(
    inventory: &SnapshotInventory,
    policies: Option<Vec<SnapshotRetentionPolicy>>,
    dry_run: bool,
) -> Result<RetentionPlan, SnapshotError> {
    let plan = apply_retention_policy(inventory, policies)?;

    if !dry_run && !plan.snapshots_to_delete.is_empty() {
        // Execute deletions
        for id in &plan.snapshots_to_delete {
            delete_snapshot(*id)?;
        }
    }

    Ok(plan)
}

/// Get all protected snapshots.
pub fn get_protected_snapshots() -> Result<Vec<SnapshotMetadata>, SnapshotError> {
    let inventory = get_snapshot_inventory(None)?;
    Ok(inventory.protected().into_iter().cloned().collect())
}

/// Get snapshots eligible for deletion.
pub fn get_deletable_snapshots() -> Result<Vec<SnapshotMetadata>, SnapshotError> {
    let inventory = get_snapshot_inventory(None)?;
    let deletable: Vec<SnapshotMetadata> = inventory
        .snapshots
        .into_iter()
        .filter(|s| !s.is_protected() && s.state == SnapshotState::Created)
        .collect();
    Ok(deletable)
}

// ---------------------------------------------------------------------------
// Retention Plan Display
// ---------------------------------------------------------------------------

impl RetentionPlan {
    pub fn summary(&self) -> String {
        format!(
            "Retention Plan: {} to delete, {} to keep, ~{} bytes reclaimable",
            self.snapshots_to_delete.len(),
            self.snapshots_to_keep.len(),
            self.total_bytes_to_reclaim
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    #[test]
    fn test_retention_plan_new() {
        let plan = RetentionPlan::new();
        assert!(plan.is_empty());
        assert_eq!(plan.total_bytes_to_reclaim, 0);
    }

    #[test]
    fn test_snapshot_protected() {
        let mut meta = SnapshotMetadata {
            id: SnapshotId::new(),
            name: "test".to_string(),
            lv_name: "test".to_string(),
            origin_lv: "lv-root".to_string(),
            vg_name: "mark-vg".to_string(),
            pool_name: "mark-pool".to_string(),
            kind: SnapshotKind::Manual,
            state: SnapshotState::Created,
            health: SnapshotHealth::Healthy,
            consistency: SnapshotConsistency::CrashConsistent,
            consistency_hooks_executed: vec![],
            consistency_hooks_failed: vec![],
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            deleted_at: None,
            origin_size_bytes: 0,
            pool_data_percent_at_creation: 0,
            pool_metadata_percent_at_creation: 0,
            current_pool_data_percent: 0,
            current_pool_metadata_percent: 0,
            update_transaction_id: None,
            mai_checkpoint_created: false,
            mai_checkpoint_id: None,
            mai_checkpoint_status: None,
            protection: SnapshotProtection::new(),
            retention_policy: SnapshotRetentionPolicy::for_kind(SnapshotKind::Manual),
            update_tx_pre_snapshot_id: None,
            update_tx_post_snapshot_id: None,
            rollback_reference_count: 0,
            description: None,
            last_verified_at: None,
            verification_status: None,
            size_bytes: 0,
        };

        // Manual snapshots should be protected
        assert!(is_snapshot_protected(&meta));

        // Change to hourly
        meta.kind = SnapshotKind::Hourly;
        assert!(!is_snapshot_protected(&meta));

        // Mark as protected
        meta.protection.protected_from_auto_deletion = true;
        assert!(is_snapshot_protected(&meta));
    }
}
