//! Snapshot lifecycle management for Mark Linux LVM Thin storage.
//!
//! Provides controlled snapshot lifecycle management for ext4 root filesystem
//! on LVM thin-provisioned storage. Integrates with thin pool monitoring,
//! update transactions, MAI data separation, and recovery operations.

// Re-export all public types
pub use consistency::*;
pub use creation::*;
pub use error::*;
pub use inventory::*;
pub use journal::*;
pub use mai_integration::*;
pub use metadata::*;
pub use recovery::*;
pub use retention::*;
pub use rollback_contract::*;
pub use types::*;
pub use update_integration::*;
pub use validation::*;

// Public API functions
pub use creation::{create_snapshot, validate_snapshot_creation};
pub use inventory::{SnapshotFilter, get_snapshot_metadata, list_snapshots};
pub use journal::{OperationJournalEntry, get_operation_journal, record_operation};
pub use mai_integration::{MaiCheckpointStatus, request_mai_checkpoint};
pub use recovery::{get_recovery_metadata, is_rollback_candidate, list_recovery_candidates};
pub use retention::{RetentionPlan, apply_retention_policy};
pub use rollback_contract::{
    get_rollback_candidates, get_rollback_status, prepare_rollback_request,
    submit_rollback_request, validate_rollback_candidate,
};
pub use types::is_snapshot_protected;
pub use update_integration::{
    complete_post_update_snapshot, get_last_known_good, prepare_pre_update_snapshot,
    promote_to_last_known_good,
};
pub use validation::{
    validate_snapshot_creation_prerequisites, validate_snapshot_creation_prerequisites_dry_run,
};

// ---------------------------------------------------------------------------
// Module declarations
// ---------------------------------------------------------------------------

pub mod consistency;
pub mod creation;
pub mod error;
pub mod inventory;
pub mod journal;
pub mod mai_integration;
pub mod metadata;
pub mod recovery;
pub mod retention;
pub mod rollback_contract;
pub mod types;
pub mod update_integration;
pub mod validation;
