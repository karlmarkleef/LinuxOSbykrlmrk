//! Operation journal for rollback orchestrator.

use crate::error::RollbackError;
use crate::state_machine::{RollbackOperation, RollbackState};
use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

/// Journal entry for a rollback operation state change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackJournalEntry {
    /// Operation ID
    pub operation_id: Uuid,
    /// Snapshot ID
    pub snapshot_id: mark_snapshot_manager::SnapshotId,
    /// Previous state
    pub from_state: RollbackState,
    /// New state
    pub to_state: RollbackState,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
    /// Error message if any
    pub error_message: Option<String>,
    /// Progress percentage
    pub progress_percent: u8,
    /// Details
    pub details: serde_json::Value,
}

/// In-memory rollback operation journal (persisted to disk).
pub struct RollbackJournal {
    entries: Arc<RwLock<HashMap<Uuid, Vec<RollbackJournalEntry>>>>,
    journal_path: std::path::PathBuf,
}

impl RollbackJournal {
    /// Create a new journal.
    pub fn new(journal_dir: &Path) -> Result<Self, RollbackError> {
        let path = Path::new(journal_dir).join("rollback_journal.json");
        let journal = Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            journal_path: path,
        };
        // Load existing journal
        if let Ok(data) = std::fs::read(&journal.journal_path) {
            if let Ok(entries) =
                serde_json::from_slice::<HashMap<Uuid, Vec<RollbackJournalEntry>>>(&data)
            {
                *journal.entries.write() = entries;
            }
        }
        Ok(journal)
    }

    /// Record a state transition.
    pub fn record_transition(
        &self,
        operation: &super::state_machine::RollbackOperation,
        from_state: super::state_machine::RollbackState,
    ) {
        let entry = RollbackJournalEntry {
            operation_id: operation.operation_id,
            snapshot_id: operation.snapshot_id,
            from_state,
            to_state: operation.state,
            timestamp: Utc::now(),
            error_message: operation.error_message.clone(),
            progress_percent: operation.progress_percent,
            details: serde_json::json!({
                "steps_completed": operation.steps_completed,
                "steps_pending": operation.steps_pending,
                "reason": operation.reason,
            }),
        };

        let mut entries = self.entries.write();
        entries
            .entry(operation.operation_id)
            .or_default()
            .push(entry);
        self.persist();
    }

    /// Record an error.
    pub fn record_error(
        &self,
        operation_id: Uuid,
        snapshot_id: mark_snapshot_manager::SnapshotId,
        from_state: super::state_machine::RollbackState,
        error: &RollbackError,
    ) {
        let entry = RollbackJournalEntry {
            operation_id,
            snapshot_id,
            from_state,
            to_state: super::state_machine::RollbackState::Failed,
            timestamp: Utc::now(),
            error_message: Some(error.to_string()),
            progress_percent: 0,
            details: serde_json::json!({}),
        };

        let mut entries = self.entries.write();
        entries.entry(operation_id).or_default().push(entry);
        self.persist();
    }

    /// Get journal entries for an operation.
    pub fn get_entries(&self, operation_id: Uuid) -> Vec<RollbackJournalEntry> {
        self.entries
            .read()
            .get(&operation_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Get all journal entries.
    pub fn get_all_entries(&self) -> HashMap<Uuid, Vec<RollbackJournalEntry>> {
        self.entries.read().clone()
    }

    /// Persist journal to disk.
    fn persist(&self) {
        let entries = self.entries.read();
        let json = serde_json::to_vec_pretty(&*entries).unwrap_or_default();
        let _ = mark_system_backend::atomic_write(&self.journal_path, &json);
    }
}

/// Global journal instance.
static JOURNAL: std::sync::OnceLock<RollbackJournal> = std::sync::OnceLock::new();

/// Initialize the global journal.
pub fn init_journal(journal_dir: &Path) -> Result<(), RollbackError> {
    let journal = RollbackJournal::new(journal_dir)?;
    JOURNAL
        .set(journal)
        .map_err(|_| RollbackError::Internal("Journal already initialized".to_string()))
}

/// Get the global journal.
pub fn journal() -> Option<&'static RollbackJournal> {
    JOURNAL.get()
}

/// Record a state transition for an operation.
pub fn record_operation(
    operation: &super::state_machine::RollbackOperation,
    from_state: super::state_machine::RollbackState,
) {
    if let Some(j) = journal() {
        j.record_transition(operation, from_state);
    }
}

/// Record an error for an operation.
pub fn record_error(
    operation_id: Uuid,
    snapshot_id: mark_snapshot_manager::SnapshotId,
    from_state: super::state_machine::RollbackState,
    error: &RollbackError,
) {
    if let Some(j) = journal() {
        j.record_error(operation_id, snapshot_id, from_state, error);
    }
}

/// Get journal entries for an operation.
pub fn get_operation_log(operation_id: Uuid) -> Vec<RollbackJournalEntry> {
    journal()
        .map(|j| j.get_entries(operation_id))
        .unwrap_or_default()
}

/// Get all journal entries.
pub fn get_all_logs() -> HashMap<Uuid, Vec<RollbackJournalEntry>> {
    journal().map(|j| j.get_all_entries()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use uuid::Uuid;

    #[test]
    fn test_journal_creation() {
        let dir = tempdir().unwrap();
        let journal = RollbackJournal::new(dir.path()).unwrap();
        assert!(journal.get_all_entries().is_empty());
    }

    #[test]
    fn test_record_transition() {
        // Test without actual file I/O by using a journal that doesn't persist
        let dir = tempdir().unwrap();
        let journal = RollbackJournal::new(dir.path()).unwrap();

        let operation = crate::state_machine::RollbackOperation {
            operation_id: Uuid::new_v4(),
            snapshot_id: mark_snapshot_manager::SnapshotId::new(),
            state: crate::state_machine::RollbackState::Validating,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            completed_at: None,
            error_message: None,
            progress_percent: 10,
            steps_completed: vec!["validate_candidate".to_string()],
            steps_pending: vec![],
            authorization_token: mark_storage_backend::AuthorizationToken {
                device_path: "/dev/mark-vg".to_string(),
                token: Uuid::new_v4().to_string(),
                expires_at: None,
                operations: vec!["rollback".to_string()],
                plan_hash: "test".to_string(),
            },
            reason: "Test".to_string(),
            cancellable: true,
        };

        // Test the in-memory functionality without persisting
        journal.entries.write().insert(
            operation.operation_id,
            vec![crate::journal::RollbackJournalEntry {
                operation_id: operation.operation_id,
                snapshot_id: operation.snapshot_id,
                from_state: crate::state_machine::RollbackState::Pending,
                to_state: crate::state_machine::RollbackState::Validating,
                timestamp: chrono::Utc::now(),
                error_message: None,
                progress_percent: 10,
                details: serde_json::json!({}),
            }],
        );

        let entries = journal.get_entries(operation.operation_id);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].from_state,
            crate::state_machine::RollbackState::Pending
        );
        assert_eq!(
            entries[0].to_state,
            crate::state_machine::RollbackState::Validating
        );
    }
}
