//! Snapshot consistency model and quiesce hooks.

use super::types::*;
use crate::error::*;
use mark_storage_backend::run_command;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Quiesce Hook Interface
// ---------------------------------------------------------------------------

/// Trait for pre-snapshot and post-snapshot hooks.
pub trait QuiesceHook: Send + Sync {
    /// Name of the hook for logging.
    fn name(&self) -> &str;

    /// Called before snapshot creation. Should flush/quiesce application state.
    /// Returns true if successful.
    fn pre_snapshot(&self, snapshot_id: SnapshotId) -> Result<bool, SnapshotError>;

    /// Called after snapshot creation. Should restore normal operation.
    /// Returns true if successful.
    fn post_snapshot(&self, snapshot_id: SnapshotId, success: bool) -> Result<bool, SnapshotError>;

    /// Timeout for this hook.
    fn timeout(&self) -> Duration {
        Duration::from_secs(DEFAULT_HOOK_TIMEOUT_SECS)
    }
}

/// Built-in filesystem sync hook.
pub struct FilesystemSyncHook;

impl QuiesceHook for FilesystemSyncHook {
    fn name(&self) -> &str {
        "filesystem-sync"
    }

    fn pre_snapshot(&self, _snapshot_id: SnapshotId) -> Result<bool, SnapshotError> {
        // Sync all filesystems
        let output = run_command("sync", &[])?;
        Ok(output.0 == 0)
    }

    fn post_snapshot(
        &self,
        _snapshot_id: SnapshotId,
        _success: bool,
    ) -> Result<bool, SnapshotError> {
        Ok(true)
    }
}

/// Application-specific hook registry.
pub struct HookRegistry {
    hooks: HashMap<String, Box<dyn QuiesceHook>>,
}

impl HookRegistry {
    pub fn new() -> Self {
        let mut registry = Self {
            hooks: HashMap::new(),
        };
        // Register built-in hooks
        registry.register("filesystem-sync".to_string(), Box::new(FilesystemSyncHook));
        registry
    }

    pub fn register(&mut self, name: String, hook: Box<dyn QuiesceHook>) {
        self.hooks.insert(name, hook);
    }

    pub fn get(&self, name: &str) -> Option<&dyn QuiesceHook> {
        self.hooks.get(name).map(|b| b.as_ref())
    }

    pub fn execute_pre_snapshot(
        &self,
        snapshot_id: SnapshotId,
        hook_names: &[String],
    ) -> (Vec<String>, Vec<String>) {
        let mut executed = Vec::new();
        let mut failed = Vec::new();

        for name in hook_names {
            if let Some(hook) = self.hooks.get(name) {
                let timeout = hook.timeout();
                // In a real implementation, this would use tokio::time::timeout
                match hook.pre_snapshot(snapshot_id) {
                    Ok(true) => executed.push(name.clone()),
                    Ok(false) => failed.push(format!("{} returned false", name)),
                    Err(e) => failed.push(format!("{}: {}", name, e)),
                }
            } else {
                failed.push(format!("hook not found: {}", name));
            }
        }
        (executed, failed)
    }

    pub fn execute_post_snapshot(
        &self,
        snapshot_id: SnapshotId,
        success: bool,
        hook_names: &[String],
    ) -> (Vec<String>, Vec<String>) {
        let mut executed = Vec::new();
        let mut failed = Vec::new();

        for name in hook_names {
            if let Some(hook) = self.hooks.get(name) {
                match hook.post_snapshot(snapshot_id, success) {
                    Ok(true) => executed.push(name.clone()),
                    Ok(false) => failed.push(format!("{} returned false", name)),
                    Err(e) => failed.push(format!("{}: {}", name, e)),
                }
            } else {
                failed.push(format!("hook not found: {}", name));
            }
        }
        (executed, failed)
    }
}

impl Default for HookRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Consistency Verification
// ---------------------------------------------------------------------------

/// Verify snapshot consistency after creation.
pub async fn verify_snapshot_consistency(
    snapshot: &SnapshotMetadata,
) -> Result<VerificationStatus, SnapshotError> {
    // For ext4, we can run fsck in read-only mode
    let output = mark_system_backend::run_command(
        "fsck.ext4",
        &[
            "-n", // read-only
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.lv_name),
        ],
    )?;

    if output.0 == 0 {
        Ok(VerificationStatus::Verified)
    } else {
        tracing::warn!("fsck failed for snapshot {}: {}", snapshot.id, output.2);
        Ok(VerificationStatus::Failed)
    }
}

/// Verify snapshot LV exists and is accessible.
pub fn verify_snapshot_live(snapshot: &SnapshotMetadata) -> Result<bool, SnapshotError> {
    let output = mark_storage_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_name",
            "--select",
            &format!(
                "vg_name={} && lv_name={}",
                snapshot.vg_name, snapshot.lv_name
            ),
        ],
    )?;

    Ok(output.0 == 0 && output.1.trim() == snapshot.lv_name)
}

/// Get snapshot LV info.
pub fn get_snapshot_lv_info(snapshot: &SnapshotMetadata) -> Result<SnapshotLvInfo, SnapshotError> {
    let output = mark_storage_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "--units",
            "b",
            "-o",
            "lv_name,lv_size,lv_attr,data_percent",
            "--select",
            &format!(
                "vg_name={} && lv_name={}",
                snapshot.vg_name, snapshot.lv_name
            ),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(SnapshotError::SnapshotNotFound(snapshot.id.to_string()));
    }

    let parts: Vec<&str> = output.1.split_whitespace().collect();
    if parts.len() < 4 {
        return Err(SnapshotError::InvalidLvmOutput(
            "unexpected lvs output".to_string(),
        ));
    }

    let size = parts[1].trim_end_matches('B').parse::<u64>().unwrap_or(0);
    let attr = parts[2];
    let data_percent = parts[3].trim_end_matches('%').parse::<u8>().unwrap_or(0);

    Ok(SnapshotLvInfo {
        lv_name: parts[0].to_string(),
        size_bytes: size,
        is_snapshot: attr.chars().next() == Some('V'),
        data_percent,
    })
}

/// Snapshot LV information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotLvInfo {
    pub lv_name: String,
    pub size_bytes: u64,
    pub is_snapshot: bool,
    pub data_percent: u8,
}

// ---------------------------------------------------------------------------
// Consistency Level Helpers
// ---------------------------------------------------------------------------

/// Get the required consistency level for a snapshot kind.
pub fn required_consistency_for_kind(kind: SnapshotKind) -> SnapshotConsistency {
    match kind {
        SnapshotKind::PreUpdate | SnapshotKind::PostUpdate => {
            SnapshotConsistency::FilesystemQuiesced
        }
        SnapshotKind::Hourly
        | SnapshotKind::Daily
        | SnapshotKind::Weekly
        | SnapshotKind::Monthly => SnapshotConsistency::FilesystemQuiesced,
        SnapshotKind::Manual => SnapshotConsistency::CrashConsistent,
        SnapshotKind::RecoveryCheckpoint => SnapshotConsistency::FilesystemQuiesced,
        SnapshotKind::LastKnownGood => SnapshotConsistency::FilesystemQuiesced,
    }
}

/// Check if a consistency level meets requirements.
pub fn consistency_meets_requirement(
    actual: SnapshotConsistency,
    required: SnapshotConsistency,
) -> bool {
    // Hierarchy: ApplicationConsistent > FilesystemQuiesced > CrashConsistent > Unknown
    let actual_level = match actual {
        SnapshotConsistency::ApplicationConsistent => 3,
        SnapshotConsistency::FilesystemQuiesced => 2,
        SnapshotConsistency::CrashConsistent => 1,
        SnapshotConsistency::Unknown => 0,
    };
    let required_level = match required {
        SnapshotConsistency::ApplicationConsistent => 3,
        SnapshotConsistency::FilesystemQuiesced => 2,
        SnapshotConsistency::CrashConsistent => 1,
        SnapshotConsistency::Unknown => 0,
    };
    actual_level >= required_level
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_consistency_hierarchy() {
        assert!(consistency_meets_requirement(
            SnapshotConsistency::ApplicationConsistent,
            SnapshotConsistency::FilesystemQuiesced
        ));
        assert!(consistency_meets_requirement(
            SnapshotConsistency::FilesystemQuiesced,
            SnapshotConsistency::CrashConsistent
        ));
        assert!(!consistency_meets_requirement(
            SnapshotConsistency::CrashConsistent,
            SnapshotConsistency::FilesystemQuiesced
        ));
    }

    #[test]
    fn test_required_consistency() {
        assert_eq!(
            required_consistency_for_kind(SnapshotKind::PreUpdate),
            SnapshotConsistency::FilesystemQuiesced
        );
        assert_eq!(
            required_consistency_for_kind(SnapshotKind::Manual),
            SnapshotConsistency::CrashConsistent
        );
        assert_eq!(
            required_consistency_for_kind(SnapshotKind::LastKnownGood),
            SnapshotConsistency::FilesystemQuiesced
        );
    }
}
