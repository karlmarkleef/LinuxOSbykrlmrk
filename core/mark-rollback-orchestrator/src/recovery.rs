//! Recovery integration for rollback orchestrator.

use crate::error::RollbackError;
use crate::state_machine::{RollbackOperation, RollbackState};
use chrono::{DateTime, Utc};
use mark_snapshot_manager::{
    SnapshotHealth, SnapshotId, SnapshotKind, SnapshotMetadata, SnapshotState,
};
use mark_system_backend;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Recovery status for a rollback operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryStatus {
    /// Operation ID
    pub operation_id: Uuid,
    /// Whether rollback can be recovered
    pub recoverable: bool,
    /// Current recovery state
    pub recovery_state: RecoveryState,
    /// Last known good state
    pub last_known_state: Option<RollbackState>,
    /// Recommended recovery action
    pub recommended_action: RecoveryAction,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

/// Recovery state for interrupted operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecoveryState {
    /// No recovery needed
    NotNeeded,
    /// Recovery in progress
    InProgress,
    /// Recovery completed
    Completed,
    /// Recovery failed
    Failed,
    /// Manual intervention required
    ManualIntervention,
}

/// Recommended recovery action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecoveryAction {
    /// No action needed
    None,
    /// Retry from last state
    Retry,
    /// Rollback to previous state
    Rollback,
    /// Manual recovery required
    Manual,
    /// Reboot into recovery environment
    RebootRecovery,
}

/// Recovery metadata for export.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryMetadata {
    /// Operation ID
    pub operation_id: Uuid,
    /// Snapshot ID
    pub snapshot_id: mark_snapshot_manager::SnapshotId,
    /// Snapshot metadata
    pub snapshot: SnapshotMetadata,
    /// Operation state
    pub operation_state: RollbackState,
    /// Recovery status
    pub recovery_status: RecoveryStatus,
    /// Journal entries
    pub journal_entries: Vec<super::journal::RollbackJournalEntry>,
    /// Export timestamp
    pub exported_at: DateTime<Utc>,
}

/// Check if an interrupted rollback can be recovered.
pub async fn check_recovery_status(operation_id: Uuid) -> Result<RecoveryStatus, RollbackError> {
    let operation = super::execution::get_rollback_status(operation_id)
        .ok_or(RollbackError::OperationNotFound(operation_id.to_string()))?;

    let recoverable = is_recoverable(&operation);
    let recommended_action = determine_recovery_action(&operation);

    Ok(RecoveryStatus {
        operation_id,
        recoverable,
        recovery_state: if recoverable {
            if operation.state.is_terminal() {
                RecoveryState::NotNeeded
            } else {
                RecoveryState::InProgress
            }
        } else {
            RecoveryState::Failed
        },
        last_known_state: Some(operation.state),
        recommended_action,
        timestamp: Utc::now(),
    })
}

/// Check if an operation is recoverable.
fn is_recoverable(operation: &RollbackOperation) -> bool {
    // Can recover from non-terminal states or failed states
    matches!(
        operation.state,
        crate::state_machine::RollbackState::Pending
            | crate::state_machine::RollbackState::Validating
            | crate::state_machine::RollbackState::PreMergeChecks
            | crate::state_machine::RollbackState::DeactivatingOrigin
            | crate::state_machine::RollbackState::Merging
            | crate::state_machine::RollbackState::PostMergeVerification
            | crate::state_machine::RollbackState::ReactivatingOrigin
            | crate::state_machine::RollbackState::Failed
    )
}

/// Determine recommended recovery action.
fn determine_recovery_action(operation: &RollbackOperation) -> RecoveryAction {
    use crate::state_machine::RollbackState;

    match operation.state {
        RollbackState::Pending | RollbackState::Validating | RollbackState::PreMergeChecks => {
            RecoveryAction::Retry
        }
        RollbackState::DeactivatingOrigin => RecoveryAction::Retry,
        RollbackState::Merging => {
            // If merge was in progress, we may need to verify and continue
            RecoveryAction::Retry
        }
        RollbackState::PostMergeVerification | RollbackState::ReactivatingOrigin => {
            RecoveryAction::Retry
        }
        RollbackState::Failed => {
            if operation
                .error_message
                .as_ref()
                .map_or(false, |e| e.contains("merge"))
            {
                RecoveryAction::RebootRecovery
            } else {
                RecoveryAction::Retry
            }
        }
        RollbackState::Cancelled => RecoveryAction::None,
        RollbackState::Completed => RecoveryAction::None,
        RollbackState::Recovered => RecoveryAction::None,
    }
}

/// Get recovery status for an operation.
pub fn get_recovery_status(operation_id: Uuid) -> Result<RecoveryStatus, RollbackError> {
    // This is a sync wrapper for the async function
    // In real usage, call the async version
    let operation = super::execution::get_rollback_status(operation_id)
        .ok_or(RollbackError::OperationNotFound(operation_id.to_string()))?;

    let recoverable = is_recoverable(&operation);
    let recommended_action = determine_recovery_action(&operation);

    Ok(RecoveryStatus {
        operation_id,
        recoverable,
        recovery_state: if recoverable {
            if operation.state.is_terminal() {
                RecoveryState::NotNeeded
            } else {
                RecoveryState::InProgress
            }
        } else {
            RecoveryState::Failed
        },
        last_known_state: Some(operation.state),
        recommended_action,
        timestamp: Utc::now(),
    })
}

/// Export recovery metadata for an operation.
pub fn export_recovery_metadata(operation_id: Uuid) -> Result<RecoveryMetadata, RollbackError> {
    let operation = super::execution::get_rollback_status(operation_id)
        .ok_or(RollbackError::OperationNotFound(operation_id.to_string()))?;

    let snapshot = get_snapshot_metadata_sync(operation.snapshot_id)?;
    let recovery_status = get_recovery_status(operation_id)?;
    let journal_entries = super::journal::get_operation_log(operation_id);

    Ok(RecoveryMetadata {
        operation_id,
        snapshot_id: operation.snapshot_id,
        snapshot,
        operation_state: operation.state,
        recovery_status,
        journal_entries,
        exported_at: Utc::now(),
    })
}

/// Get snapshot metadata synchronously.
fn get_snapshot_metadata_sync(snapshot_id: SnapshotId) -> Result<SnapshotMetadata, RollbackError> {
    mark_snapshot_manager::get_snapshot_metadata(snapshot_id)
        .map_err(|e| RollbackError::SnapshotValidation(e))
}

/// Recover an interrupted rollback operation.
pub async fn recover_rollback(operation_id: Uuid) -> Result<RollbackOperation, RollbackError> {
    let operation = super::execution::get_rollback_status(operation_id)
        .ok_or(RollbackError::OperationNotFound(operation_id.to_string()))?;

    if !is_recoverable(&operation) {
        return Err(RollbackError::InvalidStateTransition(
            "Operation is not in a recoverable state".to_string(),
        ));
    }

    // Reset to appropriate state based on current state
    let target_state = determine_recovery_target_state(&operation);
    let sm = super::execution::state_machine();
    let operation = sm.transition(operation_id, target_state)?;

    // Re-execute from the recovery point
    super::execution::execute_rollback_phases(operation).await
}

/// Determine target state for recovery.
fn determine_recovery_target_state(operation: &RollbackOperation) -> RollbackState {
    use crate::state_machine::RollbackState;

    match operation.state {
        RollbackState::Pending | RollbackState::Validating => RollbackState::Validating,
        RollbackState::PreMergeChecks => RollbackState::PreMergeChecks,
        RollbackState::DeactivatingOrigin => RollbackState::DeactivatingOrigin,
        RollbackState::Merging => RollbackState::Merging,
        RollbackState::PostMergeVerification => RollbackState::PostMergeVerification,
        RollbackState::ReactivatingOrigin => RollbackState::ReactivatingOrigin,
        RollbackState::Failed => {
            // Go back to the last completed step
            if operation
                .steps_completed
                .contains(&"merge_snapshot".to_string())
            {
                RollbackState::PostMergeVerification
            } else if operation
                .steps_completed
                .contains(&"deactivate_origin".to_string())
            {
                RollbackState::Merging
            } else if operation
                .steps_completed
                .contains(&"pre_merge_checks".to_string())
            {
                RollbackState::DeactivatingOrigin
            } else {
                RollbackState::PreMergeChecks
            }
        }
        _ => RollbackState::Validating,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_machine::RollbackState;

    #[test]
    fn test_is_recoverable() {
        assert!(is_recoverable(&create_test_operation(
            RollbackState::Pending
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::Validating
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::PreMergeChecks
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::DeactivatingOrigin
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::Merging
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::PostMergeVerification
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::ReactivatingOrigin
        )));
        assert!(is_recoverable(&create_test_operation(
            RollbackState::Failed
        )));

        assert!(!is_recoverable(&create_test_operation(
            RollbackState::Completed
        )));
        assert!(!is_recoverable(&create_test_operation(
            RollbackState::Cancelled
        )));
        assert!(!is_recoverable(&create_test_operation(
            RollbackState::Recovered
        )));
    }

    #[test]
    fn test_determine_recovery_action() {
        assert_eq!(
            determine_recovery_action(&create_test_operation(RollbackState::Pending)),
            RecoveryAction::Retry
        );
        assert_eq!(
            determine_recovery_action(&create_test_operation(RollbackState::Merging)),
            RecoveryAction::Retry
        );
        assert_eq!(
            determine_recovery_action(&create_test_operation(RollbackState::Failed)),
            RecoveryAction::Retry
        );
        assert_eq!(
            determine_recovery_action(&create_test_operation(RollbackState::Completed)),
            RecoveryAction::None
        );
        assert_eq!(
            determine_recovery_action(&create_test_operation(RollbackState::Cancelled)),
            RecoveryAction::None
        );
    }

    fn create_test_operation(state: RollbackState) -> RollbackOperation {
        RollbackOperation {
            operation_id: uuid::Uuid::new_v4(),
            snapshot_id: mark_snapshot_manager::SnapshotId::new(),
            state,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            completed_at: None,
            error_message: None,
            progress_percent: 0,
            steps_completed: Vec::new(),
            steps_pending: Vec::new(),
            authorization_token: mark_storage_backend::AuthorizationToken {
                device_path: "/dev/mark-vg".to_string(),
                token: uuid::Uuid::new_v4().to_string(),
                expires_at: None,
                operations: vec!["rollback".to_string()],
                plan_hash: "test".to_string(),
            },
            reason: "Test".to_string(),
            cancellable: true,
        }
    }
}
