//! Snapshot metadata storage and retrieval.

use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use mark_lvm_allocation::{
    LV_ROOT, THIN_POOL_NAME, VG_NAME, VG_RESERVE_MAX_PERCENT, VG_RESERVE_MIN_PERCENT,
};
use mark_system_backend::{atomic_write, ensure_dir, run_command};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use uuid::Uuid;

// Re-export public types from types module
pub use crate::types::{SnapshotFilter, SnapshotRetentionPolicy};

// ---------------------------------------------------------------------------
// Metadata Storage Path
// ---------------------------------------------------------------------------

/// Directory where snapshot metadata is stored.
const METADATA_DIR: &str = "/var/lib/marklinux/snapshots";

/// Get the metadata file path for a snapshot.
fn metadata_path(snapshot_id: SnapshotId) -> std::path::PathBuf {
    Path::new(METADATA_DIR).join(format!("{}.json", snapshot_id))
}

/// Get the metadata directory path.
fn metadata_dir() -> std::path::PathBuf {
    Path::new(METADATA_DIR).to_path_buf()
}

/// Ensure metadata directory exists.
fn ensure_metadata_dir() -> Result<(), SnapshotError> {
    ensure_dir(Path::new(METADATA_DIR)).map_err(|e| SnapshotError::SystemBackend(e.to_string()))
}

// ---------------------------------------------------------------------------
// Save/Load Metadata
// ---------------------------------------------------------------------------

/// Save snapshot metadata to disk.
pub fn save_snapshot_metadata(metadata: &SnapshotMetadata) -> Result<(), SnapshotError> {
    ensure_metadata_dir()?;
    let path = metadata_path(metadata.id);
    let json = serde_json::to_vec_pretty(metadata).map_err(|e| SnapshotError::Json(e))?;
    atomic_write(&path, &json).map_err(|e| SnapshotError::SystemBackend(e.to_string()))
}

/// Load snapshot metadata from disk.
pub fn load_snapshot_metadata(snapshot_id: SnapshotId) -> Result<SnapshotMetadata, SnapshotError> {
    let path = metadata_path(snapshot_id);
    if !path.exists() {
        return Err(SnapshotError::SnapshotNotFound(snapshot_id.to_string()));
    }
    let json = std::fs::read(&path).map_err(|e| SnapshotError::SystemBackend(e.to_string()))?;
    serde_json::from_slice(&json).map_err(|e| SnapshotError::Json(e))
}

/// Delete snapshot metadata file.
pub fn delete_snapshot_metadata(snapshot_id: SnapshotId) -> Result<(), SnapshotError> {
    let path = metadata_path(snapshot_id);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| SnapshotError::SystemBackend(e.to_string()))?;
    }
    Ok(())
}

/// List all snapshot metadata files.
pub fn list_snapshot_metadata_files() -> Result<Vec<SnapshotId>, SnapshotError> {
    let dir = metadata_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut ids = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| SnapshotError::SystemBackend(e.to_string()))? {
        let entry = entry.map_err(|e| SnapshotError::SystemBackend(e.to_string()))?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                if let Ok(uuid) = Uuid::parse_str(stem) {
                    ids.push(SnapshotId::from_uuid(uuid));
                }
            }
        }
    }
    Ok(ids)
}

/// Load all snapshot metadata.
pub fn load_all_snapshots() -> Result<Vec<SnapshotMetadata>, SnapshotError> {
    let ids = list_snapshot_metadata_files()?;
    let mut snapshots = Vec::new();
    for id in ids {
        match load_snapshot_metadata(id) {
            Ok(meta) => snapshots.push(meta),
            Err(e) => {
                tracing::warn!("Failed to load snapshot {}: {}", id, e);
            }
        }
    }
    Ok(snapshots)
}

// ---------------------------------------------------------------------------
// Snapshot Creation Metadata Helpers
// ---------------------------------------------------------------------------

/// Create initial snapshot metadata from creation result.
pub fn create_metadata_from_result(
    result: &SnapshotCreateResult,
    request: &SnapshotCreateRequest,
) -> SnapshotMetadata {
    let now = Utc::now();
    SnapshotMetadata {
        id: result.snapshot_id,
        name: result.snapshot_name.clone(),
        lv_name: result.lv_name.clone(),
        origin_lv: result.origin_lv.clone(),
        vg_name: result.vg_name.clone(),
        pool_name: result.pool_name.clone(),
        kind: request.kind,
        state: result.state,
        health: SnapshotHealth::Unknown, // Will be updated after verification
        consistency: result.consistency,
        consistency_hooks_executed: result.consistency_hooks_executed.clone(),
        consistency_hooks_failed: result.consistency_hooks_failed.clone(),
        created_at: result.created_at,
        updated_at: Utc::now(),
        deleted_at: None,
        origin_size_bytes: result.origin_size_bytes,
        pool_data_percent_at_creation: result.pool_data_percent_at_creation,
        pool_metadata_percent_at_creation: result.pool_metadata_percent_at_creation,
        current_pool_data_percent: request.mai_checkpoint_requested as u8, // placeholder
        current_pool_metadata_percent: 0,                                  // placeholder
        update_transaction_id: request.update_transaction_id.clone(),
        mai_checkpoint_created: result.mai_checkpoint_created,
        mai_checkpoint_id: result.mai_checkpoint_id.clone(),
        mai_checkpoint_status: None,
        protection: SnapshotProtection::new(),
        retention_policy: SnapshotRetentionPolicy::for_kind(request.kind),
        update_tx_pre_snapshot_id: None,
        update_tx_post_snapshot_id: None,
        rollback_reference_count: 0,
        description: request.description.clone(),
        last_verified_at: None,
        verification_status: None,
        size_bytes: 0, // Will be updated after creation
    }
}

/// Update snapshot metadata after creation.
pub fn update_metadata_after_creation(
    metadata: &mut SnapshotMetadata,
    size_bytes: u64,
    pool_data_percent: u8,
    pool_metadata_percent: u8,
) {
    metadata.size_bytes = size_bytes;
    metadata.current_pool_data_percent = pool_data_percent;
    metadata.current_pool_metadata_percent = pool_metadata_percent;
    metadata.updated_at = Utc::now();
}

/// Update snapshot state.
pub fn update_snapshot_state(metadata: &mut SnapshotMetadata, state: SnapshotState) {
    metadata.state = state;
    metadata.updated_at = Utc::now();
}

/// Update snapshot health.
pub fn update_snapshot_health(metadata: &mut SnapshotMetadata, health: SnapshotHealth) {
    metadata.health = health;
    metadata.updated_at = Utc::now();
}

/// Mark snapshot as deleted.
pub fn mark_snapshot_deleted(metadata: &mut SnapshotMetadata) {
    metadata.state = SnapshotState::Deleted;
    metadata.deleted_at = Some(Utc::now());
    metadata.updated_at = Utc::now();
}

/// Increment rollback reference count.
pub fn increment_rollback_ref(metadata: &mut SnapshotMetadata) {
    metadata.protection.referenced_by_rollback = true;
    metadata.rollback_reference_count += 1;
    metadata.updated_at = Utc::now();
}

/// Decrement rollback reference count.
pub fn decrement_rollback_ref(metadata: &mut SnapshotMetadata) {
    if metadata.rollback_reference_count > 0 {
        metadata.rollback_reference_count -= 1;
        if metadata.rollback_reference_count == 0 {
            metadata.protection.referenced_by_rollback = false;
        }
        metadata.updated_at = Utc::now();
    }
}

/// Mark as LastKnownGood.
pub fn mark_as_last_known_good(metadata: &mut SnapshotMetadata) {
    metadata.kind = SnapshotKind::LastKnownGood;
    metadata.protection.is_last_known_good = true;
    metadata.protection.protected_from_auto_deletion = true;
    metadata.updated_at = Utc::now();
}

/// Mark as recovery checkpoint.
pub fn mark_as_recovery_checkpoint(metadata: &mut SnapshotMetadata) {
    metadata.kind = SnapshotKind::RecoveryCheckpoint;
    metadata.protection.is_recovery_checkpoint = true;
    metadata.protection.protected_from_auto_deletion = true;
    metadata.updated_at = Utc::now();
}

/// Set MAI checkpoint info.
pub fn set_mai_checkpoint_info(
    metadata: &mut SnapshotMetadata,
    checkpoint_id: String,
    status: crate::mai_integration::MaiCheckpointStatus,
) {
    metadata.mai_checkpoint_created = true;
    metadata.mai_checkpoint_id = Some(checkpoint_id);
    metadata.mai_checkpoint_status = Some(status);
    metadata.updated_at = Utc::now();
}

/// Update verification status.
pub fn update_verification_status(metadata: &mut SnapshotMetadata, status: VerificationStatus) {
    metadata.verification_status = Some(status);
    metadata.last_verified_at = Some(Utc::now());
    metadata.updated_at = Utc::now();
}

// ---------------------------------------------------------------------------
// Snapshot Query Functions
// ---------------------------------------------------------------------------

/// Get snapshot metadata by ID.
pub fn get_snapshot_metadata(snapshot_id: SnapshotId) -> Result<SnapshotMetadata, SnapshotError> {
    load_snapshot_metadata(snapshot_id)
}

/// List all snapshots with optional filter.
pub fn list_snapshots(
    filter: Option<SnapshotFilter>,
) -> Result<Vec<SnapshotMetadata>, SnapshotError> {
    let all = load_all_snapshots()?;
    let filtered = match filter {
        Some(f) => all.into_iter().filter(|s| f.matches(s)).collect(),
        None => all,
    };
    Ok(filtered)
}

/// Get snapshot inventory.
pub fn get_snapshot_inventory(
    filter: Option<SnapshotFilter>,
) -> Result<SnapshotInventory, SnapshotError> {
    let snapshots = list_snapshots(filter)?;
    Ok(SnapshotInventory::new(snapshots))
}

/// Check if snapshot exists.
pub fn snapshot_exists(snapshot_id: SnapshotId) -> bool {
    metadata_path(snapshot_id).exists()
}

/// Delete snapshot metadata.
pub fn delete_snapshot(snapshot_id: SnapshotId) -> Result<(), SnapshotError> {
    delete_snapshot_metadata(snapshot_id)
}
