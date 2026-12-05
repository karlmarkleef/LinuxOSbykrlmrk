//! Operation journal and concurrency control for snapshot operations.

use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use mark_system_backend::atomic_write;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Operation Journal Entry
// ---------------------------------------------------------------------------

/// Type of operation being journaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationType {
    CreateSnapshot,
    DeleteSnapshot,
    ApplyRetention,
    PreUpdateSnapshot,
    PostUpdateSnapshot,
    PromoteLastKnownGood,
    RollbackRequest,
    MAICheckpoint,
    RecoveryCheckpoint,
}

/// State of a journaled operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationJournalState {
    /// Operation not yet started.
    NotStarted,
    /// Operation in progress.
    InProgress,
    /// Operation completed successfully.
    Completed,
    /// Operation failed.
    Failed,
    /// Operation outcome uncertain (e.g., interrupted).
    Uncertain,
}

/// A single entry in the operation journal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationJournalEntry {
    pub operation_id: Uuid,
    pub operation_type: OperationType,
    pub snapshot_id: Option<SnapshotId>,
    pub state: OperationJournalState,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<u64>,
    pub error_message: Option<String>,
    pub details: serde_json::Value,
    pub retry_count: u32,
    pub parent_operation_id: Option<Uuid>,
}

/// In-memory operation journal (persisted to disk on each update).
#[derive(Clone)]
pub struct OperationJournal {
    entries: Arc<RwLock<HashMap<Uuid, OperationJournalEntry>>>,
    journal_path: std::path::PathBuf,
}

impl OperationJournal {
    pub fn new(journal_dir: &Path) -> Result<Self, SnapshotError> {
        let path = Path::new(journal_dir).join("operations.json");
        let journal = Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            journal_path: path,
        };
        // Load existing journal
        if let Ok(data) = std::fs::read(&journal.journal_path) {
            if let Ok(entries) =
                serde_json::from_slice::<HashMap<Uuid, OperationJournalEntry>>(&data)
            {
                *journal.entries.write() = entries;
            }
        }
        Ok(journal)
    }

    /// Record the start of an operation.
    pub fn record_start(
        &self,
        operation_type: OperationType,
        snapshot_id: Option<SnapshotId>,
        details: serde_json::Value,
        parent_operation_id: Option<Uuid>,
    ) -> Uuid {
        let operation_id = Uuid::new_v4();
        let entry = OperationJournalEntry {
            operation_id,
            operation_type,
            snapshot_id,
            state: OperationJournalState::InProgress,
            started_at: Utc::now(),
            completed_at: None,
            duration_ms: None,
            error_message: None,
            details,
            retry_count: 0,
            parent_operation_id,
        };
        self.entries.write().insert(operation_id, entry);
        self.persist();
        operation_id
    }

    /// Record completion of an operation.
    pub fn record_completion(
        &self,
        operation_id: Uuid,
        success: bool,
        error_message: Option<String>,
        details: Option<serde_json::Value>,
    ) {
        let mut entries = self.entries.write();
        if let Some(entry) = entries.get_mut(&operation_id) {
            entry.state = if success {
                OperationJournalState::Completed
            } else {
                OperationJournalState::Failed
            };
            entry.completed_at = Some(Utc::now());
            entry.duration_ms =
                Some((entry.completed_at.unwrap() - entry.started_at).num_milliseconds() as u64);
            entry.error_message = error_message;
            if let Some(d) = details {
                entry.details = d;
            }
            self.persist_locked(&entries);
        }
    }

    /// Record an uncertain outcome (e.g., interrupted operation).
    pub fn record_uncertain(&self, operation_id: Uuid, error_message: Option<String>) {
        let mut entries = self.entries.write();
        if let Some(entry) = entries.get_mut(&operation_id) {
            entry.state = OperationJournalState::Uncertain;
            entry.completed_at = Some(Utc::now());
            entry.duration_ms = Some((Utc::now() - entry.started_at).num_milliseconds() as u64);
            entry.error_message = error_message;
            self.persist_locked(&entries);
        }
    }

    /// Increment retry count for an operation.
    pub fn increment_retry(&self, operation_id: Uuid) {
        let mut entries = self.entries.write();
        if let Some(entry) = entries.get_mut(&operation_id) {
            entry.retry_count += 1;
            self.persist_locked(&entries);
        }
    }

    /// Get a journal entry by ID.
    pub fn get_entry(&self, operation_id: Uuid) -> Option<OperationJournalEntry> {
        self.entries.read().get(&operation_id).cloned()
    }

    /// Get all entries for a snapshot.
    pub fn get_entries_for_snapshot(&self, snapshot_id: SnapshotId) -> Vec<OperationJournalEntry> {
        self.entries
            .read()
            .values()
            .filter(|e| e.snapshot_id == Some(snapshot_id))
            .cloned()
            .collect()
    }

    /// Get all entries.
    pub fn get_all_entries(&self) -> Vec<OperationJournalEntry> {
        self.entries.read().values().cloned().collect()
    }

    /// Get entries by state.
    pub fn get_entries_by_state(&self, state: OperationJournalState) -> Vec<OperationJournalEntry> {
        self.entries
            .read()
            .values()
            .filter(|e| e.state == state)
            .cloned()
            .collect()
    }

    /// Get uncertain operations that need recovery.
    pub fn get_uncertain_operations(&self) -> Vec<OperationJournalEntry> {
        self.get_entries_by_state(OperationJournalState::Uncertain)
    }

    /// Get in-progress operations.
    pub fn get_in_progress_operations(&self) -> Vec<OperationJournalEntry> {
        self.get_entries_by_state(OperationJournalState::InProgress)
    }

    /// Persist journal to disk.
    fn persist(&self) {
        let entries = self.entries.read();
        self.persist_locked(&entries);
    }

    fn persist_locked(&self, entries: &HashMap<Uuid, OperationJournalEntry>) {
        let json = serde_json::to_vec_pretty(entries).unwrap_or_default();
        let _ = mark_system_backend::atomic_write(&self.journal_path, &json);
    }

    /// Clean up old completed entries (keep last N).
    pub fn cleanup(&self, keep_count: usize) {
        let mut entries = self.entries.write();
        let mut all: Vec<_> = entries.drain().collect();
        all.sort_by(|a, b| b.1.started_at.cmp(&a.1.started_at));
        if all.len() > keep_count {
            let to_remove: Vec<_> = all.iter().skip(keep_count).map(|(id, _)| *id).collect();
            for id in to_remove {
                // Already drained, nothing to do
            }
            // Re-insert kept entries
            for (id, entry) in all.into_iter().take(keep_count) {
                entries.insert(id, entry);
            }
        }
        self.persist_locked(&entries);
    }
}

// Global journal instance (lazy initialization)
static JOURNAL: Lazy<Mutex<Option<OperationJournal>>> = Lazy::new(|| Mutex::new(None));

use once_cell::sync::Lazy;

/// Initialize the global operation journal.
pub fn init_journal(journal_dir: &Path) -> Result<(), SnapshotError> {
    let journal = OperationJournal::new(journal_dir)?;
    let mut guard = JOURNAL.lock();
    *guard = Some(journal);
    Ok(())
}

/// Get the global journal instance.
pub fn get_journal() -> Option<Arc<OperationJournal>> {
    let guard = JOURNAL.lock();
    (*guard).as_ref().map(|j| Arc::new(j.clone()))
}

/// Record the start of an operation (uses global journal).
pub fn record_operation_start(
    operation_type: OperationType,
    snapshot_id: Option<SnapshotId>,
    details: serde_json::Value,
    parent_operation_id: Option<Uuid>,
) -> Option<Uuid> {
    get_journal().map(|j| j.record_start(operation_type, snapshot_id, details, parent_operation_id))
}

/// Alias for record_operation_start for compatibility.
pub fn record_operation(
    operation_type: OperationType,
    snapshot_id: Option<SnapshotId>,
    details: serde_json::Value,
    parent_operation_id: Option<Uuid>,
) -> Option<Uuid> {
    record_operation_start(operation_type, snapshot_id, details, parent_operation_id)
}

/// Record completion of an operation.
pub fn record_operation_completion(
    operation_id: Uuid,
    success: bool,
    error_message: Option<String>,
    details: Option<serde_json::Value>,
) {
    if let Some(j) = get_journal() {
        j.record_completion(operation_id, success, error_message, details);
    }
}

/// Record uncertain outcome.
pub fn record_operation_uncertain(operation_id: Uuid, error_message: Option<String>) {
    if let Some(j) = get_journal() {
        j.record_uncertain(operation_id, error_message);
    }
}

/// Increment retry count.
pub fn increment_operation_retry(operation_id: Uuid) {
    if let Some(j) = get_journal() {
        j.increment_retry(operation_id);
    }
}

/// Get operation journal entry.
pub fn get_operation_journal(operation_id: Uuid) -> Option<OperationJournalEntry> {
    get_journal().and_then(|j| j.get_entry(operation_id))
}

/// Get all journal entries.
pub fn get_all_journal_entries() -> Vec<OperationJournalEntry> {
    get_journal()
        .map(|j| j.get_all_entries())
        .unwrap_or_default()
}

/// Get entries for a snapshot.
pub fn get_journal_entries_for_snapshot(snapshot_id: SnapshotId) -> Vec<OperationJournalEntry> {
    get_journal()
        .map(|j| j.get_entries_for_snapshot(snapshot_id))
        .unwrap_or_default()
}

/// Get uncertain operations.
pub fn get_uncertain_operations() -> Vec<OperationJournalEntry> {
    get_journal()
        .map(|j| j.get_uncertain_operations())
        .unwrap_or_default()
}

/// Get in-progress operations.
pub fn get_in_progress_operations() -> Vec<OperationJournalEntry> {
    get_journal()
        .map(|j| j.get_in_progress_operations())
        .unwrap_or_default()
}

/// Initialize journal with default path.
pub fn init_default_journal() -> Result<(), SnapshotError> {
    init_journal(Path::new("/var/lib/marklinux/snapshots/journal"))
}

// ---------------------------------------------------------------------------
// Concurrency Control
// ---------------------------------------------------------------------------

/// Lock manager for snapshot operations.
pub struct SnapshotLockManager {
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl SnapshotLockManager {
    pub fn new() -> Self {
        Self {
            locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Acquire a lock for a specific resource (e.g., snapshot ID, VG name).
    pub async fn acquire(&self, resource: &str) -> Result<SnapshotLock, SnapshotError> {
        let lock = self
            .locks
            .lock()
            .entry(resource.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone();

        Ok(SnapshotLock { lock })
    }
}

/// RAII lock guard.
pub struct SnapshotLock {
    lock: Arc<Mutex<()>>,
}

impl SnapshotLock {
    /// Lock the resource (blocks until acquired).
    pub fn lock(&self) -> parking_lot::MutexGuard<'_, ()> {
        self.lock.lock()
    }
}

impl Default for SnapshotLockManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Global lock manager instance.
static LOCK_MANAGER: Lazy<SnapshotLockManager> = Lazy::new(SnapshotLockManager::new);

/// Get the global lock manager.
pub fn lock_manager() -> &'static SnapshotLockManager {
    &LOCK_MANAGER
}

/// Acquire a lock for a snapshot operation.
pub async fn acquire_snapshot_lock(snapshot_id: SnapshotId) -> Result<SnapshotLock, SnapshotError> {
    lock_manager()
        .acquire(&format!("snapshot-{}", snapshot_id))
        .await
}

/// Acquire a lock for VG operations.
pub async fn acquire_vg_lock() -> Result<SnapshotLock, SnapshotError> {
    lock_manager().acquire("vg-mark-vg").await
}

/// Acquire a lock for thin pool operations.
pub async fn acquire_pool_lock() -> Result<SnapshotLock, SnapshotError> {
    lock_manager().acquire("pool-mark-pool").await
}

// ---------------------------------------------------------------------------
// Idempotency Keys
// ---------------------------------------------------------------------------

/// Generate an idempotency key for an operation.
pub fn generate_idempotency_key(
    operation_type: OperationType,
    snapshot_id: Option<SnapshotId>,
    details: &serde_json::Value,
) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    operation_type.hash(&mut hasher);
    if let Some(id) = snapshot_id {
        id.0.hash(&mut hasher);
    }
    details.to_string().hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

/// Check if an operation with the same idempotency key was already completed.
pub fn check_idempotency(key: &str) -> bool {
    // Would check against a persistent store of completed operations
    // For now, return false (no deduplication)
    false
}
