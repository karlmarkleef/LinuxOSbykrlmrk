//! Core data types for the Snapshot Manager.

use chrono::{DateTime, Utc};
use mark_lvm_allocation::{
    LV_HOME, LV_MAI_DATA, LV_RECOVERY, LV_ROOT, LV_SWAP, THIN_POOL_NAME, VG_NAME,
    VG_RESERVE_MAX_PERCENT, VG_RESERVE_MIN_PERCENT,
};
use mark_storage_backend::AuthorizationToken;
use mark_thin_pool_monitor::{SnapshotPressure, ThinPoolHealth};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Approved volume group name.
pub const VG_NAME_CONST: &str = VG_NAME;

/// Approved thin pool name.
pub const THIN_POOL_NAME_CONST: &str = THIN_POOL_NAME;

/// Approved logical volume names.
pub const LV_ROOT_CONST: &str = LV_ROOT;
pub const LV_HOME_CONST: &str = LV_HOME;
pub const LV_SWAP_CONST: &str = LV_SWAP;
pub const LV_RECOVERY_CONST: &str = LV_RECOVERY;
pub const LV_MAI_DATA_CONST: &str = LV_MAI_DATA;

/// Minimum VG reserve percentage.
pub const VG_RESERVE_MIN_PERCENT_CONST: u8 = VG_RESERVE_MIN_PERCENT;

/// Maximum VG reserve percentage.
pub const VG_RESERVE_MAX_PERCENT_CONST: u8 = VG_RESERVE_MAX_PERCENT;

/// Default snapshot name prefix for automatic snapshots.
pub const AUTO_SNAPSHOT_PREFIX: &str = "mark-auto";

/// Snapshot name prefix for manual snapshots.
pub const MANUAL_SNAPSHOT_PREFIX: &str = "mark-manual";

/// Snapshot name prefix for pre-update snapshots.
pub const PRE_UPDATE_PREFIX: &str = "mark-pre";

/// Snapshot name prefix for post-update snapshots.
pub const POST_UPDATE_PREFIX: &str = "mark-post";

/// Snapshot name prefix for recovery checkpoints.
pub const RECOVERY_CHECKPOINT_PREFIX: &str = "mark-recovery";

/// Snapshot name prefix for LastKnownGood snapshots.
pub const LAST_KNOWN_GOOD_PREFIX: &str = "mark-lkg";

/// Maximum snapshot name length (LVM limit).
pub const MAX_SNAPSHOT_NAME_LENGTH: usize = 128;

/// Default hook timeout in seconds.
pub const DEFAULT_HOOK_TIMEOUT_SECS: u64 = 30;

/// Maximum hook timeout in seconds.
pub const MAX_HOOK_TIMEOUT_SECS: u64 = 300;

/// Default operation timeout in seconds.
pub const DEFAULT_OPERATION_TIMEOUT_SECS: u64 = 60;

/// Maximum operation timeout in seconds.
pub const MAX_OPERATION_TIMEOUT_SECS: u64 = 600;

// ---------------------------------------------------------------------------
// Snapshot Identification
// ---------------------------------------------------------------------------

/// Unique identifier for a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotId(pub Uuid);

impl SnapshotId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for SnapshotId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for SnapshotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<Uuid> for SnapshotId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

impl From<SnapshotId> for Uuid {
    fn from(id: SnapshotId) -> Self {
        id.0
    }
}

/// Unique identifier for an update transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UpdateTransactionId(pub Uuid);

impl UpdateTransactionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for UpdateTransactionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for UpdateTransactionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<Uuid> for UpdateTransactionId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

impl From<UpdateTransactionId> for Uuid {
    fn from(id: UpdateTransactionId) -> Self {
        id.0
    }
}

// ---------------------------------------------------------------------------
// Snapshot Kinds
// ---------------------------------------------------------------------------

/// Category of snapshot for retention and management.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotKind {
    /// Created before a system update.
    PreUpdate,
    /// Created after a successful system update.
    PostUpdate,
    /// Hourly automatic snapshot.
    Hourly,
    /// Daily automatic snapshot.
    Daily,
    /// Weekly automatic snapshot.
    Weekly,
    /// Monthly automatic snapshot.
    Monthly,
    /// User-initiated manual snapshot.
    Manual,
    /// Recovery environment checkpoint.
    RecoveryCheckpoint,
    /// Last known good boot state.
    LastKnownGood,
}

impl SnapshotKind {
    /// Get the default retention count for this kind.
    pub fn default_retention(&self) -> usize {
        match self {
            SnapshotKind::PreUpdate => 5,
            SnapshotKind::PostUpdate => 5,
            SnapshotKind::Hourly => 6,
            SnapshotKind::Daily => 7,
            SnapshotKind::Weekly => 4,
            SnapshotKind::Monthly => 3,
            SnapshotKind::Manual => usize::MAX, // Manual snapshots never auto-expire
            SnapshotKind::RecoveryCheckpoint => usize::MAX,
            SnapshotKind::LastKnownGood => usize::MAX,
        }
    }

    /// Check if this kind is protected from automatic deletion.
    pub fn is_protected(&self) -> bool {
        matches!(
            self,
            SnapshotKind::Manual | SnapshotKind::RecoveryCheckpoint | SnapshotKind::LastKnownGood
        )
    }

    /// Get the default name prefix for this kind.
    pub fn prefix(&self) -> &'static str {
        match self {
            SnapshotKind::PreUpdate => PRE_UPDATE_PREFIX,
            SnapshotKind::PostUpdate => POST_UPDATE_PREFIX,
            SnapshotKind::Hourly => AUTO_SNAPSHOT_PREFIX,
            SnapshotKind::Daily => AUTO_SNAPSHOT_PREFIX,
            SnapshotKind::Weekly => AUTO_SNAPSHOT_PREFIX,
            SnapshotKind::Monthly => AUTO_SNAPSHOT_PREFIX,
            SnapshotKind::Manual => MANUAL_SNAPSHOT_PREFIX,
            SnapshotKind::RecoveryCheckpoint => RECOVERY_CHECKPOINT_PREFIX,
            SnapshotKind::LastKnownGood => LAST_KNOWN_GOOD_PREFIX,
        }
    }

    /// Check if this is an automatic (non-manual) snapshot kind.
    pub fn is_automatic(&self) -> bool {
        !matches!(self, SnapshotKind::Manual)
    }
}

// ---------------------------------------------------------------------------
// Snapshot State
// ---------------------------------------------------------------------------

/// Current state of a snapshot in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotState {
    /// Snapshot creation in progress.
    Creating,
    /// Snapshot successfully created and available.
    Created,
    /// Snapshot deletion in progress.
    Deleting,
    /// Snapshot deleted.
    Deleted,
    /// Snapshot merge (rollback) in progress.
    Merging,
    /// Snapshot merge completed.
    Merged,
    /// Snapshot in error state.
    Error,
    /// State unknown (e.g., after interrupted operation).
    Unknown,
}

impl SnapshotState {
    /// Check if the snapshot is in a terminal state.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            SnapshotState::Created | SnapshotState::Deleted | SnapshotState::Merged
        )
    }

    /// Check if the snapshot is in a transitional state.
    pub fn is_transitional(&self) -> bool {
        matches!(
            self,
            SnapshotState::Creating | SnapshotState::Deleting | SnapshotState::Merging
        )
    }

    /// Check if the snapshot is available for use.
    pub fn is_available(&self) -> bool {
        matches!(self, SnapshotState::Created)
    }
}

// ---------------------------------------------------------------------------
// Snapshot Health
// ---------------------------------------------------------------------------

/// Health status of a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotHealth {
    /// Snapshot is healthy and usable.
    Healthy,
    /// Snapshot has minor issues but is usable.
    Degraded,
    /// Snapshot is corrupted or unusable.
    Corrupted,
    /// Health status unknown.
    Unknown,
}

impl SnapshotHealth {
    /// Check if snapshot is usable for rollback.
    pub fn is_usable_for_rollback(&self) -> bool {
        matches!(self, SnapshotHealth::Healthy | SnapshotHealth::Degraded)
    }
}

// ---------------------------------------------------------------------------
// Snapshot Consistency Model
// ---------------------------------------------------------------------------

/// Consistency guarantee level of a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotConsistency {
    /// Crash-consistent: filesystem state as if power was pulled.
    CrashConsistent,
    /// Filesystem-quiesced: filesystem buffers flushed, no app guarantees.
    FilesystemQuiesced,
    /// Application-consistent: apps notified and flushed their data.
    ApplicationConsistent,
    /// Consistency level unknown.
    Unknown,
}

impl SnapshotConsistency {
    /// Get the default consistency level for automatic snapshots.
    pub fn default_for_automatic() -> Self {
        SnapshotConsistency::FilesystemQuiesced
    }

    /// Get the default consistency level for manual snapshots.
    pub fn default_for_manual() -> Self {
        SnapshotConsistency::CrashConsistent
    }

    /// Check if this consistency level provides application guarantees.
    pub fn has_application_guarantees(&self) -> bool {
        matches!(self, SnapshotConsistency::ApplicationConsistent)
    }
}

// ---------------------------------------------------------------------------
// Snapshot Retention Policy
// ---------------------------------------------------------------------------

/// Retention policy for a snapshot category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRetentionPolicy {
    pub kind: SnapshotKind,
    pub max_count: usize,
    pub protected: bool,
}

impl SnapshotRetentionPolicy {
    /// Get the default retention policies.
    pub fn default_policies() -> Vec<Self> {
        vec![
            Self {
                kind: SnapshotKind::PreUpdate,
                max_count: 5,
                protected: false,
            },
            Self {
                kind: SnapshotKind::PostUpdate,
                max_count: 5,
                protected: false,
            },
            Self {
                kind: SnapshotKind::Hourly,
                max_count: 6,
                protected: false,
            },
            Self {
                kind: SnapshotKind::Daily,
                max_count: 7,
                protected: false,
            },
            Self {
                kind: SnapshotKind::Weekly,
                max_count: 4,
                protected: false,
            },
            Self {
                kind: SnapshotKind::Monthly,
                max_count: 3,
                protected: false,
            },
            Self {
                kind: SnapshotKind::Manual,
                max_count: usize::MAX,
                protected: true,
            },
            Self {
                kind: SnapshotKind::RecoveryCheckpoint,
                max_count: usize::MAX,
                protected: true,
            },
            Self {
                kind: SnapshotKind::LastKnownGood,
                max_count: usize::MAX,
                protected: true,
            },
        ]
    }

    /// Get policy for a specific kind.
    pub fn for_kind(kind: SnapshotKind) -> Self {
        Self::default_policies()
            .into_iter()
            .find(|p| p.kind == kind)
            .unwrap_or_else(|| Self {
                kind,
                max_count: kind.default_retention(),
                protected: kind.is_protected(),
            })
    }
}

// ---------------------------------------------------------------------------
// Snapshot Protection Status
// ---------------------------------------------------------------------------

/// Protection status of a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotProtection {
    /// Snapshot is protected from automatic deletion.
    pub protected_from_auto_deletion: bool,
    /// Snapshot is a recovery checkpoint.
    pub is_recovery_checkpoint: bool,
    /// Snapshot is the LastKnownGood.
    pub is_last_known_good: bool,
    /// Snapshot is a pre-update snapshot awaiting post-update.
    pub is_pending_post_update: bool,
    /// Snapshot is referenced by a pending rollback.
    pub referenced_by_rollback: bool,
}

impl SnapshotProtection {
    pub fn new() -> Self {
        Self {
            protected_from_auto_deletion: false,
            is_recovery_checkpoint: false,
            is_last_known_good: false,
            is_pending_post_update: false,
            referenced_by_rollback: false,
        }
    }

    /// Check if snapshot is protected from any deletion.
    pub fn is_fully_protected(&self) -> bool {
        self.protected_from_auto_deletion
            || self.is_recovery_checkpoint
            || self.is_last_known_good
            || self.is_pending_post_update
            || self.referenced_by_rollback
    }

    /// Check if snapshot can be automatically deleted by retention policy.
    pub fn can_auto_delete(&self) -> bool {
        !self.is_fully_protected()
    }
}

impl Default for SnapshotProtection {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Thin Pool Information (for snapshot creation validation)
// ---------------------------------------------------------------------------

/// Thin pool usage summary for snapshot creation decisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThinPoolSummary {
    pub pool_name: String,
    pub vg_name: String,
    pub total_size_bytes: u64,
    pub data_used_bytes: u64,
    pub data_percent: u8,
    pub data_level: mark_thin_pool_monitor::UsageLevel,
    pub metadata_used_bytes: u64,
    pub metadata_size_bytes: u64,
    pub metadata_percent: u8,
    pub metadata_level: mark_thin_pool_monitor::UsageLevel,
    pub health: mark_thin_pool_monitor::ThinPoolHealth,
    pub autoextend_enabled: bool,
    pub vg_free_bytes: u64,
    pub vg_free_percent: u8,
    pub reserve_percent: u8,
    pub reserve_maintained: bool,
    pub snapshot_pressure: mark_thin_pool_monitor::SnapshotPressure,
    pub measured_at: DateTime<Utc>,
}

use std::fmt;

impl ThinPoolSummary {
    /// Check if pool allows new snapshot creation.
    pub fn allows_snapshot_creation(&self) -> bool {
        // Protection mode blocks all nonessential snapshots
        if self.health == ThinPoolHealth::Protection {
            return false;
        }
        // High pressure pauses nonessential snapshots
        if self.snapshot_pressure == SnapshotPressure::PauseNonessential {
            return false;
        }
        // Reserve must be maintained
        if !self.reserve_maintained {
            return false;
        }
        true
    }

    /// Get the current snapshot pressure level.
    pub fn pressure_level(&self) -> SnapshotPressure {
        self.snapshot_pressure
    }
}

// ---------------------------------------------------------------------------
// Volume Group Summary
// ---------------------------------------------------------------------------

/// VG capacity summary for snapshot decisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VgSummary {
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

impl VgSummary {
    /// Check if VG has enough free space for a snapshot of given size.
    pub fn can_accommodate_snapshot(&self, estimated_size_bytes: u64) -> bool {
        self.free_size_bytes >= estimated_size_bytes
    }

    /// Check if VG reserve is maintained.
    pub fn reserve_maintained(&self) -> bool {
        self.reserve_maintained
    }
}

// ---------------------------------------------------------------------------
// Snapshot Creation Request
// ---------------------------------------------------------------------------

/// Request to create a new snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotCreateRequest {
    pub kind: SnapshotKind,
    pub origin_lv: String, // Must be "lv-root"
    pub vg_name: String,   // Must be "mark-vg"
    pub pool_name: String, // Must be "mark-pool"
    pub description: Option<String>,
    pub consistency: Option<SnapshotConsistency>,
    pub quiesce_hooks: Vec<String>, // Hook commands to run before snapshot
    pub update_transaction_id: Option<String>,
    pub mai_checkpoint_requested: bool,
    pub dry_run: bool,
}

impl SnapshotCreateRequest {
    /// Create a request for an automatic pre-update snapshot.
    pub fn pre_update(update_tx_id: String) -> Self {
        Self {
            kind: SnapshotKind::PreUpdate,
            origin_lv: LV_ROOT_CONST.to_string(),
            vg_name: VG_NAME_CONST.to_string(),
            pool_name: THIN_POOL_NAME_CONST.to_string(),
            description: Some(format!(
                "Pre-update snapshot for transaction {}",
                update_tx_id
            )),
            consistency: Some(SnapshotConsistency::FilesystemQuiesced),
            quiesce_hooks: Vec::new(),
            update_transaction_id: Some(update_tx_id),
            mai_checkpoint_requested: true,
            dry_run: false,
        }
    }

    /// Create a request for a post-update snapshot.
    pub fn post_update(update_tx_id: String) -> Self {
        Self {
            kind: SnapshotKind::PostUpdate,
            origin_lv: LV_ROOT_CONST.to_string(),
            vg_name: VG_NAME_CONST.to_string(),
            pool_name: THIN_POOL_NAME_CONST.to_string(),
            description: Some(format!(
                "Post-update snapshot for transaction {}",
                update_tx_id
            )),
            consistency: Some(SnapshotConsistency::FilesystemQuiesced),
            quiesce_hooks: Vec::new(),
            update_transaction_id: Some(update_tx_id),
            mai_checkpoint_requested: true,
            dry_run: false,
        }
    }

    /// Create a request for a manual snapshot.
    pub fn manual(description: String) -> Self {
        Self {
            kind: SnapshotKind::Manual,
            origin_lv: LV_ROOT_CONST.to_string(),
            vg_name: VG_NAME_CONST.to_string(),
            pool_name: THIN_POOL_NAME_CONST.to_string(),
            description: Some(description),
            consistency: Some(SnapshotConsistency::CrashConsistent),
            quiesce_hooks: Vec::new(),
            update_transaction_id: None,
            mai_checkpoint_requested: false,
            dry_run: false,
        }
    }

    /// Create a request for an hourly automatic snapshot.
    pub fn hourly() -> Self {
        Self {
            kind: SnapshotKind::Hourly,
            origin_lv: LV_ROOT_CONST.to_string(),
            vg_name: VG_NAME_CONST.to_string(),
            pool_name: THIN_POOL_NAME_CONST.to_string(),
            description: Some("Hourly automatic snapshot".to_string()),
            consistency: Some(SnapshotConsistency::FilesystemQuiesced),
            quiesce_hooks: Vec::new(),
            update_transaction_id: None,
            mai_checkpoint_requested: false,
            dry_run: false,
        }
    }

    /// Create a request for a recovery checkpoint.
    pub fn recovery_checkpoint(description: String) -> Self {
        Self {
            kind: SnapshotKind::RecoveryCheckpoint,
            origin_lv: LV_ROOT_CONST.to_string(),
            vg_name: VG_NAME_CONST.to_string(),
            pool_name: THIN_POOL_NAME_CONST.to_string(),
            description: Some(description),
            consistency: Some(SnapshotConsistency::FilesystemQuiesced),
            quiesce_hooks: Vec::new(),
            update_transaction_id: None,
            mai_checkpoint_requested: false,
            dry_run: false,
        }
    }

    /// Validate the request against required invariants.
    pub fn validate(&self) -> Result<(), crate::error::SnapshotError> {
        if self.origin_lv != LV_ROOT_CONST {
            return Err(crate::error::SnapshotError::InvalidArgument(format!(
                "origin_lv must be {}, got {}",
                LV_ROOT_CONST, self.origin_lv
            )));
        }
        if self.vg_name != VG_NAME_CONST {
            return Err(crate::error::SnapshotError::InvalidArgument(format!(
                "vg_name must be {}, got {}",
                VG_NAME_CONST, self.vg_name
            )));
        }
        if self.pool_name != THIN_POOL_NAME_CONST {
            return Err(crate::error::SnapshotError::InvalidArgument(format!(
                "pool_name must be {}, got {}",
                THIN_POOL_NAME_CONST, self.pool_name
            )));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Snapshot Creation Result
// ---------------------------------------------------------------------------

/// Result of a snapshot creation operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotCreateResult {
    pub snapshot_id: SnapshotId,
    pub snapshot_name: String,
    pub lv_name: String,
    pub vg_name: String,
    pub pool_name: String,
    pub origin_lv: String,
    pub kind: SnapshotKind,
    pub state: SnapshotState,
    pub consistency: SnapshotConsistency,
    pub created_at: DateTime<Utc>,
    pub origin_size_bytes: u64,
    pub pool_data_percent_at_creation: u8,
    pub pool_metadata_percent_at_creation: u8,
    pub mai_checkpoint_created: bool,
    pub mai_checkpoint_id: Option<String>,
    pub consistency_hooks_executed: Vec<String>,
    pub consistency_hooks_failed: Vec<String>,
    pub dry_run: bool,
    pub warnings: Vec<String>,
}

impl SnapshotCreateResult {
    /// Check if creation was fully successful.
    pub fn is_success(&self) -> bool {
        self.state == SnapshotState::Created
    }

    /// Get the LV path for this snapshot.
    pub fn lv_path(&self) -> String {
        format!("/dev/{}/{}", VG_NAME_CONST, self.lv_name)
    }
}

// ---------------------------------------------------------------------------
// Snapshot Metadata
// ---------------------------------------------------------------------------

/// Complete metadata for a snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMetadata {
    pub id: SnapshotId,
    pub name: String,
    pub lv_name: String,
    pub origin_lv: String,
    pub vg_name: String,
    pub pool_name: String,
    pub kind: SnapshotKind,
    pub state: SnapshotState,
    pub health: SnapshotHealth,
    pub consistency: SnapshotConsistency,
    pub consistency_hooks_executed: Vec<String>,
    pub consistency_hooks_failed: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub origin_size_bytes: u64,
    pub pool_data_percent_at_creation: u8,
    pub pool_metadata_percent_at_creation: u8,
    pub current_pool_data_percent: u8,
    pub current_pool_metadata_percent: u8,
    pub update_transaction_id: Option<String>,
    pub mai_checkpoint_created: bool,
    pub mai_checkpoint_id: Option<String>,
    pub mai_checkpoint_status: Option<crate::mai_integration::MaiCheckpointStatus>,
    pub protection: crate::types::SnapshotProtection,
    pub retention_policy: crate::retention::SnapshotRetentionPolicy,
    pub update_tx_pre_snapshot_id: Option<SnapshotId>,
    pub update_tx_post_snapshot_id: Option<SnapshotId>,
    pub rollback_reference_count: u32,
    pub description: Option<String>,
    // For recovery tracking
    pub last_verified_at: Option<DateTime<Utc>>,
    pub verification_status: Option<VerificationStatus>,
    pub size_bytes: u64, // Actual allocated size (for thin, this is data written)
}

impl SnapshotMetadata {
    /// Get the LV device path.
    pub fn lv_path(&self) -> String {
        format!("/dev/{}/{}", self.vg_name, self.lv_name)
    }

    /// Check if snapshot is available for rollback.
    pub fn is_rollback_candidate(&self) -> bool {
        self.state == SnapshotState::Created
            && self.health.is_usable_for_rollback()
            && !self.protection.referenced_by_rollback
    }

    /// Check if snapshot is fully protected from deletion.
    pub fn is_protected(&self) -> bool {
        self.protection.is_fully_protected() || self.kind.is_protected()
    }
}

/// Check if a snapshot is protected from deletion.
pub fn is_snapshot_protected(snapshot: &SnapshotMetadata) -> bool {
    snapshot.is_protected()
}

/// Verification status of a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerificationStatus {
    Pending,
    Verified,
    Failed,
    Skipped,
}

// ---------------------------------------------------------------------------
// Snapshot Inventory
// ---------------------------------------------------------------------------

/// Complete inventory of all snapshots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotInventory {
    pub snapshots: Vec<SnapshotMetadata>,
    pub total_count: usize,
    pub by_kind: std::collections::HashMap<SnapshotKind, usize>,
    pub by_state: std::collections::HashMap<SnapshotState, usize>,
    pub last_updated: DateTime<Utc>,
    pub total_allocated_bytes: u64,
    pub pool_data_percent: u8,
    pub pool_metadata_percent: u8,
}

// ---------------------------------------------------------------------------
// Snapshot Filter for Queries
// ---------------------------------------------------------------------------

/// Filter criteria for querying snapshots.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotFilter {
    pub kind: Option<SnapshotKind>,
    pub state: Option<SnapshotState>,
    pub health: Option<SnapshotHealth>,
    pub min_created_at: Option<DateTime<Utc>>,
    pub max_created_at: Option<DateTime<Utc>>,
    pub update_transaction_id: Option<String>,
    pub protected_only: bool,
    pub rollback_candidates_only: bool,
}

// ---------------------------------------------------------------------------
// Retention Plan
// ---------------------------------------------------------------------------

/// Plan for applying retention policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionPlan {
    pub snapshots_to_delete: Vec<SnapshotId>,
    pub snapshots_to_keep: Vec<SnapshotId>,
    pub total_bytes_to_reclaim: u64,
    pub warnings: Vec<String>,
}

impl RetentionPlan {
    pub fn new() -> Self {
        Self {
            snapshots_to_delete: Vec::new(),
            snapshots_to_keep: Vec::new(),
            total_bytes_to_reclaim: 0,
            warnings: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.snapshots_to_delete.is_empty()
    }
}

impl Default for RetentionPlan {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Rollback Contract Types (shared between recovery and rollback_contract)
// ---------------------------------------------------------------------------

/// Validation result for a rollback candidate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackValidation {
    pub valid: bool,
    pub snapshot_health_ok: bool,
    pub origin_lv_matches: bool,
    pub vg_pool_identity_ok: bool,
    pub reserve_maintained: bool,
    pub thin_pool_healthy: bool,
    pub snapshot_not_referenced_by_rollback: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Rollback request prepared for Milestone 4.6.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackRequest {
    pub request_id: Uuid,
    pub snapshot_id: SnapshotId,
    pub authorization_token: AuthorizationToken,
    pub reason: String,
    pub requested_at: DateTime<Utc>,
    pub validation: RollbackValidation,
}

/// Rollback operation status (for 4.6 tracking).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RollbackStatus {
    Pending,
    Validating,
    Merging,
    Completed,
    Failed,
    Cancelled,
}

/// Rollback operation info (tracked by 4.6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackOperation {
    pub operation_id: Uuid,
    pub request: RollbackRequest,
    pub status: RollbackStatus,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
}
