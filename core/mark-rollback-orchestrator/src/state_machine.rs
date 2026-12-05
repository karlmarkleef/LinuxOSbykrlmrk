//! Rollback state machine for tracking rollback operation lifecycle.

use super::error::RollbackError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// Current state of a rollback operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RollbackState {
    /// Operation initialized, awaiting validation
    Pending,
    /// Validating rollback candidate
    Validating,
    /// Pre-merge checks (filesystem, health, reserve)
    PreMergeChecks,
    /// Deactivating origin filesystem
    DeactivatingOrigin,
    /// Executing LVM thin snapshot merge
    Merging,
    /// Post-merge verification
    PostMergeVerification,
    /// Reactivating origin filesystem
    ReactivatingOrigin,
    /// Rollback completed successfully
    Completed,
    /// Rollback failed
    Failed,
    /// Rollback cancelled by user
    Cancelled,
    /// Rollback operation recovered from interruption
    Recovered,
}

/// Rollback operation metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackOperation {
    /// Unique operation identifier
    pub operation_id: Uuid,
    /// Snapshot being rolled back to
    pub snapshot_id: mark_snapshot_manager::SnapshotId,
    /// Current state
    pub state: RollbackState,
    /// When the operation was created
    pub created_at: DateTime<Utc>,
    /// When the operation last updated
    pub updated_at: DateTime<Utc>,
    /// When the operation completed (if applicable)
    pub completed_at: Option<DateTime<Utc>>,
    /// Error message if failed
    pub error_message: Option<String>,
    /// Progress percentage (0-100)
    pub progress_percent: u8,
    /// Steps completed
    pub steps_completed: Vec<String>,
    /// Steps remaining
    pub steps_pending: Vec<String>,
    /// Authorization token used
    pub authorization_token: mark_storage_backend::AuthorizationToken,
    /// Rollback reason
    pub reason: String,
    /// Whether operation can be cancelled
    pub cancellable: bool,
}

impl RollbackOperation {
    /// Create a new rollback operation.
    pub fn new(
        snapshot_id: mark_snapshot_manager::SnapshotId,
        authorization_token: mark_storage_backend::AuthorizationToken,
        reason: String,
    ) -> Self {
        let now = Utc::now();
        let steps_pending = vec![
            "validate_candidate".to_string(),
            "pre_merge_checks".to_string(),
            "deactivate_origin".to_string(),
            "merge_snapshot".to_string(),
            "post_merge_verification".to_string(),
            "reactivate_origin".to_string(),
        ];

        Self {
            operation_id: Uuid::new_v4(),
            snapshot_id,
            state: RollbackState::Pending,
            created_at: now,
            updated_at: now,
            completed_at: None,
            error_message: None,
            progress_percent: 0,
            steps_completed: Vec::new(),
            steps_pending,
            authorization_token,
            reason,
            cancellable: true,
        }
    }

    /// Update the state and progress.
    pub fn transition_to(&mut self, new_state: RollbackState) -> Result<(), RollbackError> {
        if !self.is_valid_transition(new_state) {
            return Err(RollbackError::InvalidStateTransition(format!(
                "Cannot transition from {:?} to {:?}",
                self.state, new_state
            )));
        }

        // Mark current step as completed
        if let Some(step) = self.current_step_name() {
            self.steps_completed.push(step.clone());
            self.steps_pending.retain(|s| s != &step);
        }

        self.state = new_state;
        self.updated_at = Utc::now();
        self.progress_percent = self.calculate_progress();

        if new_state.is_terminal() {
            self.completed_at = Some(Utc::now());
            self.cancellable = false;
        }

        Ok(())
    }

    /// Check if a state transition is valid.
    fn is_valid_transition(&self, new_state: RollbackState) -> bool {
        use RollbackState::*;
        match (self.state, new_state) {
            (Pending, Validating) => true,
            (Validating, PreMergeChecks) => true,
            (PreMergeChecks, DeactivatingOrigin) => true,
            (DeactivatingOrigin, Merging) => true,
            (Merging, PostMergeVerification) => true,
            (PostMergeVerification, ReactivatingOrigin) => true,
            (ReactivatingOrigin, Completed) => true,
            // Allow cancellation from any non-terminal state
            (_, Cancelled) if !self.state.is_terminal() => true,
            // Allow recovery from failed state
            (Failed, Recovered) => true,
            // Terminal states cannot transition
            _ => false,
        }
    }

    /// Get the name of the current step.
    fn current_step_name(&self) -> Option<String> {
        use RollbackState::*;
        match self.state {
            Pending => Some("validate_candidate".to_string()),
            Validating => Some("pre_merge_checks".to_string()),
            PreMergeChecks => Some("deactivate_origin".to_string()),
            DeactivatingOrigin => Some("merge_snapshot".to_string()),
            Merging => Some("post_merge_verification".to_string()),
            PostMergeVerification => Some("reactivate_origin".to_string()),
            ReactivatingOrigin => Some("completed".to_string()),
            _ => None,
        }
    }

    /// Calculate progress percentage based on state.
    fn calculate_progress(&self) -> u8 {
        use RollbackState::*;
        match self.state {
            Pending => 0,
            Validating => 10,
            PreMergeChecks => 20,
            DeactivatingOrigin => 35,
            Merging => 55,
            PostMergeVerification => 75,
            ReactivatingOrigin => 90,
            Completed => 100,
            Failed => self.progress_percent,
            Cancelled => self.progress_percent,
            Recovered => self.progress_percent,
        }
    }
}

impl RollbackState {
    /// Check if this is a terminal state.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            RollbackState::Completed
                | RollbackState::Failed
                | RollbackState::Cancelled
                | RollbackState::Recovered
        )
    }
}

/// State machine for managing rollback operations.
pub struct RollbackStateMachine {
    operations: parking_lot::RwLock<HashMap<Uuid, RollbackOperation>>,
}

impl RollbackStateMachine {
    pub fn new() -> Self {
        Self {
            operations: parking_lot::RwLock::new(HashMap::new()),
        }
    }

    /// Create a new rollback operation.
    pub fn create(
        &self,
        snapshot_id: mark_snapshot_manager::SnapshotId,
        authorization_token: mark_storage_backend::AuthorizationToken,
        reason: String,
    ) -> RollbackOperation {
        let op = RollbackOperation::new(snapshot_id, authorization_token, reason);
        self.operations.write().insert(op.operation_id, op.clone());
        op
    }

    /// Get an operation by ID.
    pub fn get(&self, operation_id: Uuid) -> Option<RollbackOperation> {
        self.operations.read().get(&operation_id).cloned()
    }

    /// Update an operation's state.
    pub fn transition(
        &self,
        operation_id: Uuid,
        new_state: RollbackState,
    ) -> Result<RollbackOperation, RollbackError> {
        let mut ops = self.operations.write();
        let op = ops
            .get_mut(&operation_id)
            .ok_or_else(|| RollbackError::OperationNotFound(operation_id.to_string()))?;
        op.transition_to(new_state)?;
        Ok(op.clone())
    }

    /// Set error on operation.
    pub fn set_error(
        &self,
        operation_id: Uuid,
        error: String,
    ) -> Result<RollbackOperation, RollbackError> {
        let mut ops = self.operations.write();
        let op = ops
            .get_mut(&operation_id)
            .ok_or_else(|| RollbackError::OperationNotFound(operation_id.to_string()))?;
        op.error_message = Some(error);
        op.transition_to(RollbackState::Failed)?;
        Ok(op.clone())
    }

    /// Cancel an operation.
    pub fn cancel(&self, operation_id: Uuid) -> Result<RollbackOperation, RollbackError> {
        let mut ops = self.operations.write();
        let op = ops
            .get_mut(&operation_id)
            .ok_or_else(|| RollbackError::OperationNotFound(operation_id.to_string()))?;
        if !op.cancellable {
            return Err(RollbackError::InvalidStateTransition(
                "Operation cannot be cancelled in current state".to_string(),
            ));
        }
        op.transition_to(RollbackState::Cancelled)?;
        Ok(op.clone())
    }

    /// List all operations.
    pub fn list(&self) -> Vec<RollbackOperation> {
        self.operations.read().values().cloned().collect()
    }

    /// Get operations by state.
    pub fn by_state(&self, state: RollbackState) -> Vec<RollbackOperation> {
        self.operations
            .read()
            .values()
            .filter(|op| op.state == state)
            .cloned()
            .collect()
    }
}

impl Default for RollbackStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mark_snapshot_manager::SnapshotId;
    use uuid::Uuid;

    #[test]
    fn test_state_machine_creation() {
        let sm = RollbackStateMachine::new();
        let op = sm.create(
            SnapshotId::new(),
            mark_storage_backend::AuthorizationToken {
                device_path: "/dev/mark-vg".to_string(),
                token: Uuid::new_v4().to_string(),
                expires_at: None,
                operations: vec!["rollback".to_string()],
                plan_hash: "test".to_string(),
            },
            "Test rollback".to_string(),
        );
        assert_eq!(op.state, RollbackState::Pending);
        assert_eq!(op.progress_percent, 0);
    }

    #[test]
    fn test_valid_transitions() {
        let sm = RollbackStateMachine::new();
        let op = sm.create(
            SnapshotId::new(),
            mark_storage_backend::AuthorizationToken {
                device_path: "/dev/mark-vg".to_string(),
                token: Uuid::new_v4().to_string(),
                expires_at: None,
                operations: vec!["rollback".to_string()],
                plan_hash: "test".to_string(),
            },
            "Test rollback".to_string(),
        );

        let op = sm
            .transition(op.operation_id, RollbackState::Validating)
            .unwrap();
        assert_eq!(op.state, RollbackState::Validating);
        assert_eq!(op.progress_percent, 10);

        let op = sm
            .transition(op.operation_id, RollbackState::PreMergeChecks)
            .unwrap();
        assert_eq!(op.state, RollbackState::PreMergeChecks);
        assert_eq!(op.progress_percent, 20);
    }

    #[test]
    fn test_invalid_transition() {
        let sm = RollbackStateMachine::new();
        let op = sm.create(
            SnapshotId::new(),
            mark_storage_backend::AuthorizationToken {
                device_path: "/dev/mark-vg".to_string(),
                token: Uuid::new_v4().to_string(),
                expires_at: None,
                operations: vec!["rollback".to_string()],
                plan_hash: "test".to_string(),
            },
            "Test rollback".to_string(),
        );

        // Cannot jump from Pending to Merging
        let result = sm.transition(op.operation_id, RollbackState::Merging);
        assert!(result.is_err());
    }

    #[test]
    fn test_cancellation() {
        let sm = RollbackStateMachine::new();
        let op = sm.create(
            SnapshotId::new(),
            mark_storage_backend::AuthorizationToken {
                device_path: "/dev/mark-vg".to_string(),
                token: Uuid::new_v4().to_string(),
                expires_at: None,
                operations: vec!["rollback".to_string()],
                plan_hash: "test".to_string(),
            },
            "Test rollback".to_string(),
        );

        let op = sm.cancel(op.operation_id).unwrap();
        assert_eq!(op.state, RollbackState::Cancelled);
        assert!(!op.cancellable);
    }

    #[test]
    fn test_terminal_states() {
        assert!(RollbackState::Completed.is_terminal());
        assert!(RollbackState::Failed.is_terminal());
        assert!(RollbackState::Cancelled.is_terminal());
        assert!(RollbackState::Recovered.is_terminal());
        assert!(!RollbackState::Pending.is_terminal());
        assert!(!RollbackState::Validating.is_terminal());
    }
}
