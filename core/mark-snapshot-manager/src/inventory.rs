//! Snapshot inventory and querying.

use super::metadata::*;
use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

// Re-export metadata functions
pub use super::metadata::{
    SnapshotFilter, get_snapshot_inventory, get_snapshot_metadata, list_snapshots,
    load_all_snapshots, snapshot_exists,
};

// ---------------------------------------------------------------------------
// Snapshot Inventory Implementation
// ---------------------------------------------------------------------------

impl SnapshotInventory {
    pub fn new(snapshots: Vec<SnapshotMetadata>) -> Self {
        let mut by_kind = HashMap::new();
        let mut by_state = HashMap::new();
        let mut total_allocated = 0u64;

        for snap in &snapshots {
            *by_kind.entry(snap.kind).or_insert(0) += 1;
            *by_state.entry(snap.state).or_insert(0) += 1;
            total_allocated += snap.size_bytes;
        }

        Self {
            total_count: snapshots.len(),
            by_kind,
            by_state,
            last_updated: Utc::now(),
            total_allocated_bytes: total_allocated,
            pool_data_percent: 0,
            pool_metadata_percent: 0,
            snapshots,
        }
    }

    pub fn by_kind(&self, kind: SnapshotKind) -> Vec<&SnapshotMetadata> {
        self.snapshots.iter().filter(|s| s.kind == kind).collect()
    }

    pub fn by_state(&self, state: SnapshotState) -> Vec<&SnapshotMetadata> {
        self.snapshots.iter().filter(|s| s.state == state).collect()
    }

    pub fn available(&self) -> Vec<&SnapshotMetadata> {
        self.snapshots
            .iter()
            .filter(|s| s.state == SnapshotState::Created)
            .collect()
    }

    pub fn protected(&self) -> Vec<&SnapshotMetadata> {
        self.snapshots.iter().filter(|s| s.is_protected()).collect()
    }

    pub fn rollback_candidates(&self) -> Vec<&SnapshotMetadata> {
        self.snapshots
            .iter()
            .filter(|s| s.is_rollback_candidate())
            .collect()
    }

    pub fn last_known_good(&self) -> Option<&SnapshotMetadata> {
        self.snapshots
            .iter()
            .find(|s| s.kind == SnapshotKind::LastKnownGood && s.state == SnapshotState::Created)
    }
}

// ---------------------------------------------------------------------------
// Snapshot Filter Implementation
// ---------------------------------------------------------------------------

impl SnapshotFilter {
    pub fn matches(&self, snapshot: &SnapshotMetadata) -> bool {
        if let Some(kind) = self.kind {
            if snapshot.kind != kind {
                return false;
            }
        }
        if let Some(state) = self.state {
            if snapshot.state != state {
                return false;
            }
        }
        if let Some(health) = self.health {
            if snapshot.health != health {
                return false;
            }
        }
        if let Some(min) = self.min_created_at {
            if snapshot.created_at < min {
                return false;
            }
        }
        if let Some(max) = self.max_created_at {
            if snapshot.created_at > max {
                return false;
            }
        }
        if let Some(ref tx_id) = self.update_transaction_id {
            if snapshot.update_transaction_id.as_ref() != Some(tx_id) {
                return false;
            }
        }
        if self.protected_only && !snapshot.is_protected() {
            return false;
        }
        if self.rollback_candidates_only && !snapshot.is_rollback_candidate() {
            return false;
        }
        true
    }
}
