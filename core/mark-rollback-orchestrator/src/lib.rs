//! Rollback Orchestrator for Mark Linux LVM Thin storage.
//!
//! This crate implements Milestone 4.6: the Rollback Orchestrator that executes
//! validated rollback requests from the Snapshot Manager (Milestone 4.5).
//!
//! Responsibilities:
//! - Validate rollback candidates (origin, VG/pool identity, health, reserve)
//! - Check snapshot eligibility and authorization
//! - Coordinate filesystem and volume state during rollback
//! - Execute controlled LVM thin snapshot merge operations
//! - Journal every state transition for recovery
//! - Recover safely from interrupted rollback operations
//!
//! Safety guarantees:
//! - Never merge an unrelated snapshot
//! - Never operate on an unrelated VG or LV
//! - Never force-deactivate a mounted volume without validated recovery procedure
//! - Never automatically reboot
//! - Never modify physical EFI or Windows Boot Manager
//! - Never assume LVM merge completed without checking actual state

pub mod error;
pub mod execution;
pub mod journal;
pub mod recovery;
pub mod state_machine;
pub mod validation;

// Re-export public types
pub use error::*;
pub use execution::*;
pub use journal::*;
pub use recovery::*;
pub use state_machine::*;
pub use validation::*;

// Public API functions
pub use execution::{cancel_rollback, execute_rollback, get_rollback_status};
pub use journal::{get_operation_log, record_operation};
pub use recovery::{export_recovery_metadata, get_recovery_status};
pub use validation::{get_rollback_candidates, validate_rollback_candidate};

/// Contract version for compatibility with Snapshot Manager (4.5)
pub const ROLLBACK_CONTRACT_VERSION: &str = "1.0.0";

/// Get contract version
pub fn contract_version() -> &'static str {
    ROLLBACK_CONTRACT_VERSION
}
