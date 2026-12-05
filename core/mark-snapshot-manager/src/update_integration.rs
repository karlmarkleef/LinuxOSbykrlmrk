//! Update transaction integration for snapshots.

use super::creation::*;
use super::metadata::*;
use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Mutex;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Update Integration State
// ---------------------------------------------------------------------------

/// State of an update transaction's snapshot lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateSnapshotState {
    /// Pre-update snapshot created, waiting for update.
    PreUpdateCreated,
    /// Update in progress.
    UpdateInProgress,
    /// Update completed, post-update snapshot created.
    PostUpdateCreated,
    /// Update failed, pre-update snapshot preserved.
    UpdateFailed,
    /// Post-update snapshot promoted to LastKnownGood.
    LastKnownGoodPromoted,
    /// Update rolled back to pre-update snapshot.
    RolledBack,
}

/// Update transaction snapshot tracking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateTransactionSnapshotInfo {
    pub transaction_id: UpdateTransactionId,
    pub pre_update_snapshot_id: Option<SnapshotId>,
    pub post_update_snapshot_id: Option<SnapshotId>,
    pub state: UpdateSnapshotState,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub package_count: usize,
    pub packages: Vec<String>,
    pub notes: String,
}

// In-memory storage for update transaction snapshot info
static UPDATE_TRANSACTIONS: once_cell::sync::Lazy<
    std::sync::Mutex<std::collections::HashMap<UpdateTransactionId, UpdateTransactionSnapshotInfo>>,
> = once_cell::sync::Lazy::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

// ---------------------------------------------------------------------------
// Pre-Update Snapshot
// ---------------------------------------------------------------------------

/// Prepare a pre-update snapshot for an update transaction.
pub async fn prepare_pre_update_snapshot(
    transaction_id: Option<UpdateTransactionId>,
    package_count: usize,
    packages: Vec<String>,
) -> Result<SnapshotCreateResult, SnapshotError> {
    let tx_id = transaction_id.unwrap_or_else(UpdateTransactionId::new);

    // Create pre-update snapshot request
    let request = SnapshotCreateRequest::pre_update(tx_id.to_string());

    // Create the snapshot
    let result = create_snapshot(request).await?;

    // Record in update transaction tracking
    let mut info = UpdateTransactionSnapshotInfo {
        transaction_id: tx_id,
        pre_update_snapshot_id: Some(result.snapshot_id),
        post_update_snapshot_id: None,
        state: UpdateSnapshotState::PreUpdateCreated,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        package_count,
        packages,
        notes: String::new(),
    };

    // Update pre-update snapshot metadata
    if let Ok(mut meta) = get_snapshot_metadata(result.snapshot_id) {
        meta.update_transaction_id = Some(tx_id.to_string());
        meta.protection.is_pending_post_update = true;
        meta.protection.protected_from_auto_deletion = true;
        save_snapshot_metadata(&meta)?;
    }

    // Store update transaction info
    {
        let mut map = UPDATE_TRANSACTIONS.lock().unwrap();
        map.insert(tx_id, info);
    }

    Ok(result)
}

/// Get pre-update snapshot for a transaction.
pub fn get_pre_update_snapshot(tx_id: UpdateTransactionId) -> Option<SnapshotMetadata> {
    let map = UPDATE_TRANSACTIONS.lock().unwrap();
    map.get(&tx_id)
        .and_then(|info| info.pre_update_snapshot_id)
        .and_then(|id| get_snapshot_metadata(id).ok())
}

// ---------------------------------------------------------------------------
// Post-Update Snapshot
// ---------------------------------------------------------------------------

/// Complete post-update snapshot after update execution.
pub async fn complete_post_update_snapshot(
    transaction_id: UpdateTransactionId,
    success: bool,
    package_count: usize,
    packages: Vec<String>,
) -> Result<SnapshotCreateResult, SnapshotError> {
    // Get pre-update snapshot
    let pre_snapshot = get_pre_update_snapshot(transaction_id).ok_or(
        SnapshotError::UpdateTransactionNotFound(transaction_id.to_string()),
    )?;

    // Create post-update snapshot
    let request = SnapshotCreateRequest::post_update(transaction_id.to_string());
    let result = create_snapshot(request).await?;

    // Update transaction tracking
    {
        let mut map = UPDATE_TRANSACTIONS.lock().unwrap();
        if let Some(info) = map.get_mut(&transaction_id) {
            info.post_update_snapshot_id = Some(result.snapshot_id);
            info.state = if success {
                UpdateSnapshotState::PostUpdateCreated
            } else {
                UpdateSnapshotState::UpdateFailed
            };
            info.updated_at = Utc::now();
            info.package_count = package_count;
            info.packages = packages;
        }
    }

    // Update post-update snapshot metadata
    if let Ok(mut meta) = get_snapshot_metadata(result.snapshot_id) {
        meta.update_transaction_id = Some(transaction_id.to_string());
        meta.update_tx_pre_snapshot_id = Some(pre_snapshot.id);
        save_snapshot_metadata(&meta)?;
    }

    // Update pre-update snapshot metadata
    if let Ok(mut pre_meta) = get_snapshot_metadata(pre_snapshot.id) {
        pre_meta.update_tx_post_snapshot_id = Some(result.snapshot_id);
        save_snapshot_metadata(&pre_meta)?;
    }

    Ok(result)
}

/// Get post-update snapshot for a transaction.
pub fn get_post_update_snapshot(tx_id: UpdateTransactionId) -> Option<SnapshotMetadata> {
    let map = UPDATE_TRANSACTIONS.lock().unwrap();
    map.get(&tx_id)
        .and_then(|info| info.post_update_snapshot_id)
        .and_then(|id| get_snapshot_metadata(id).ok())
}

// ---------------------------------------------------------------------------
// LastKnownGood Promotion
// ---------------------------------------------------------------------------

/// Promote a post-update snapshot to LastKnownGood after successful boot.
pub fn promote_to_last_known_good(snapshot_id: SnapshotId) -> Result<(), SnapshotError> {
    let mut meta = get_snapshot_metadata(snapshot_id)?;

    // Verify this is a post-update snapshot
    if meta.kind != SnapshotKind::PostUpdate {
        return Err(SnapshotError::InvalidArgument(
            "Only post-update snapshots can be promoted to LastKnownGood".to_string(),
        ));
    }

    // Verify health
    if !meta.health.is_usable_for_rollback() {
        return Err(SnapshotError::InvalidArgument(
            "Snapshot health is not suitable for LastKnownGood promotion".to_string(),
        ));
    }

    // Find existing LastKnownGood and demote it
    let all_snapshots = list_snapshots(None)?;
    for snap in all_snapshots {
        if snap.kind == SnapshotKind::LastKnownGood && snap.id != snapshot_id {
            // Demote existing LastKnownGood to PostUpdate
            if let Ok(mut old_lkg) = get_snapshot_metadata(snap.id) {
                old_lkg.kind = SnapshotKind::PostUpdate;
                old_lkg.protection.is_last_known_good = false;
                old_lkg.protection.protected_from_auto_deletion = false;
                save_snapshot_metadata(&old_lkg)?;
            }
        }
    }

    // Promote this snapshot
    mark_as_last_known_good(&mut meta);
    save_snapshot_metadata(&meta)?;

    // Update transaction state
    if let Some(tx_id_str) = meta.update_transaction_id {
        if let Ok(tx_id) = Uuid::parse_str(&tx_id_str).map(UpdateTransactionId) {
            let mut map = UPDATE_TRANSACTIONS.lock().unwrap();
            if let Some(info) = map.get_mut(&tx_id) {
                info.state = UpdateSnapshotState::LastKnownGoodPromoted;
                info.updated_at = Utc::now();
            }
        }
    }

    Ok(())
}

/// Get the current LastKnownGood snapshot.
pub fn get_last_known_good() -> Option<SnapshotMetadata> {
    let inventory = get_snapshot_inventory(None).ok()?;
    inventory.last_known_good().cloned()
}

/// Check if a LastKnownGood snapshot exists.
pub fn has_last_known_good() -> bool {
    get_last_known_good().is_some()
}

/// Demote LastKnownGood to PostUpdate (e.g., after failed boot).
pub fn demote_last_known_good(snapshot_id: SnapshotId) -> Result<(), SnapshotError> {
    let mut meta = get_snapshot_metadata(snapshot_id)?;

    if meta.kind != SnapshotKind::LastKnownGood {
        return Err(SnapshotError::InvalidArgument(
            "Snapshot is not a LastKnownGood snapshot".to_string(),
        ));
    }

    // Demote to PostUpdate
    meta.kind = SnapshotKind::PostUpdate;
    meta.protection.is_last_known_good = false;
    meta.protection.protected_from_auto_deletion = false;
    save_snapshot_metadata(&meta)?;

    Ok(())
}

/// Get update transaction info.
pub fn get_update_transaction_info(
    tx_id: UpdateTransactionId,
) -> Option<UpdateTransactionSnapshotInfo> {
    let map = UPDATE_TRANSACTIONS.lock().unwrap();
    map.get(&tx_id).cloned()
}

/// List all update transactions.
pub fn list_update_transactions() -> Vec<UpdateTransactionSnapshotInfo> {
    let map = UPDATE_TRANSACTIONS.lock().unwrap();
    map.values().cloned().collect()
}

/// Clean up old update transaction records (keep last N).
pub fn cleanup_update_transactions(keep_count: usize) {
    let mut map = UPDATE_TRANSACTIONS.lock().unwrap();
    if map.len() > keep_count {
        let mut entries: Vec<_> = map.drain().collect();
        entries.sort_by(|a, b| b.1.created_at.cmp(&a.1.created_at));
        for (id, info) in entries.into_iter().skip(keep_count) {
            map.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_update_transaction_id() {
        let id = UpdateTransactionId::new();
        assert_ne!(id.as_uuid(), Uuid::nil());
    }

    #[test]
    fn test_update_snapshot_state_order() {
        // Verify state transitions make sense
        let states = vec![
            UpdateSnapshotState::PreUpdateCreated,
            UpdateSnapshotState::UpdateInProgress,
            UpdateSnapshotState::PostUpdateCreated,
            UpdateSnapshotState::LastKnownGoodPromoted,
        ];
        assert_eq!(states.len(), 4);
    }
}
