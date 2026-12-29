//! Rollback execution engine for LVM thin snapshot merge operations.

use super::error::RollbackError;
use super::state_machine::{RollbackOperation, RollbackState, RollbackStateMachine};
use chrono::Utc;
use mark_snapshot_manager::{SnapshotId, SnapshotMetadata};
use mark_storage_backend::AuthorizationToken;
use std::time::Duration;
use uuid::Uuid;

/// Global rollback state machine instance.
static STATE_MACHINE: std::sync::OnceLock<RollbackStateMachine> = std::sync::OnceLock::new();

/// Get or initialize the global state machine.
pub fn state_machine() -> &'static RollbackStateMachine {
    STATE_MACHINE.get_or_init(RollbackStateMachine::new)
}

/// Verify that an [`AuthorizationToken`] authorizes a rollback against the
/// approved Mark Linux volume group.
///
/// Fails closed if the token string or plan hash is empty, the target VG is not
/// the approved Mark Linux VG, the device path does not match `/dev/<vg>`, the
/// token does not explicitly permit `"rollback"`, or the token has expired.
pub fn verify_authorization(
    token: &AuthorizationToken,
    expected_vg_name: &str,
) -> Result<(), RollbackError> {
    if token.token.trim().is_empty() {
        return Err(RollbackError::AuthorizationFailed(
            "authorization token is empty".to_string(),
        ));
    }

    if token.plan_hash.trim().is_empty() {
        return Err(RollbackError::AuthorizationFailed(
            "authorization plan hash is empty".to_string(),
        ));
    }

    if expected_vg_name != mark_lvm_allocation::VG_NAME {
        return Err(RollbackError::AuthorizationFailed(format!(
            "unapproved target volume group: expected {}, got {}",
            mark_lvm_allocation::VG_NAME,
            expected_vg_name
        )));
    }

    let expected_device = format!("/dev/{expected_vg_name}");
    if token.device_path != expected_device {
        return Err(RollbackError::AuthorizationFailed(format!(
            "device path mismatch: expected {expected_device}, got {}",
            token.device_path
        )));
    }

    if !token.operations.iter().any(|op| op == "rollback") {
        return Err(RollbackError::AuthorizationFailed(
            "authorization token does not authorize 'rollback' operation".to_string(),
        ));
    }

    if let Some(expires_at) = token.expires_at
        && Utc::now() >= expires_at
    {
        return Err(RollbackError::AuthorizationFailed(
            "authorization token expired".to_string(),
        ));
    }

    Ok(())
}

/// Execute a rollback operation.
///
/// This is the main entry point for executing a rollback. It:
/// 1. Verifies the caller's authorization token (fail closed)
/// 2. Validates the rollback candidate
/// 3. Creates the rollback operation
/// 4. Executes the state machine through all phases
/// 5. Returns the final operation status
pub async fn execute_rollback(
    snapshot_id: SnapshotId,
    authorization_token: AuthorizationToken,
    reason: String,
) -> Result<RollbackOperation, RollbackError> {
    // Enforce authorization before touching snapshot state or executing mutations.
    verify_authorization(&authorization_token, mark_lvm_allocation::VG_NAME)?;

    // Validate candidate first
    let validation = super::validation::validate_rollback_candidate(snapshot_id).await?;
    if !validation.valid {
        return Err(RollbackError::NotEligible(format!(
            "Rollback validation failed: {}",
            validation.errors.join(", ")
        )));
    }

    // Create operation
    let operation = state_machine().create(snapshot_id, authorization_token, reason);

    // Execute rollback phases
    execute_rollback_phases(operation).await
}

/// Execute all rollback phases.
pub async fn execute_rollback_phases(
    mut operation: RollbackOperation,
) -> Result<RollbackOperation, RollbackError> {
    // Fail closed if the operation carries an unauthorized or expired token.
    verify_authorization(&operation.authorization_token, mark_lvm_allocation::VG_NAME)?;

    let snapshot_id = operation.snapshot_id;

    // Phase 1: Validating
    operation = transition_or_fail(state_machine(), operation, RollbackState::Validating).await?;

    // Phase 2: Pre-merge checks
    operation =
        transition_or_fail(state_machine(), operation, RollbackState::PreMergeChecks).await?;
    let snapshot = get_snapshot_metadata(snapshot_id).await?;
    verify_authorization(&operation.authorization_token, &snapshot.vg_name)?;
    pre_merge_checks(&snapshot).await?;

    // Phase 3: Deactivating origin filesystem
    operation = transition_or_fail(
        state_machine(),
        operation,
        RollbackState::DeactivatingOrigin,
    )
    .await?;
    deactivate_origin_filesystem(&snapshot).await?;

    // Phase 4: Merging snapshot
    operation = transition_or_fail(state_machine(), operation, RollbackState::Merging).await?;
    merge_snapshot(&snapshot).await?;

    // Phase 5: Post-merge verification
    operation = transition_or_fail(
        state_machine(),
        operation,
        RollbackState::PostMergeVerification,
    )
    .await?;
    verify_post_merge(&snapshot).await?;

    // Phase 6: Reactivating origin filesystem
    operation = transition_or_fail(
        state_machine(),
        operation,
        RollbackState::ReactivatingOrigin,
    )
    .await?;
    reactivate_origin_filesystem(&snapshot).await?;

    // Complete
    operation = transition_or_fail(state_machine(), operation, RollbackState::Completed).await?;

    Ok(operation)
}

/// Helper to transition state or return error with operation state.
async fn transition_or_fail(
    sm: &crate::state_machine::RollbackStateMachine,
    operation: RollbackOperation,
    new_state: RollbackState,
) -> Result<RollbackOperation, RollbackError> {
    sm.transition(operation.operation_id, new_state)
        .map_err(|e| {
            RollbackError::InvalidStateTransition(format!(
                "Failed to transition to {:?}: {}",
                new_state, e
            ))
        })
}

/// Pre-merge checks: verify snapshot still valid, check thin pool, verify reserve.
async fn pre_merge_checks(snapshot: &SnapshotMetadata) -> Result<(), RollbackError> {
    // Verify snapshot still exists and is valid
    let validation = super::validation::validate_rollback_candidate(snapshot.id).await?;
    if !validation.valid {
        return Err(RollbackError::NotEligible(format!(
            "Pre-merge validation failed: {}",
            validation.errors.join(", ")
        )));
    }

    // Check thin pool is healthy
    let policy = mark_thin_pool_monitor::MonitoringPolicy::default();
    let status = mark_thin_pool_monitor::collect_status(&policy)
        .map_err(|e| RollbackError::ThinPoolUnhealthy(e.to_string()))?;
    if status.pool_usage.health == mark_thin_pool_monitor::ThinPoolHealth::Protection {
        return Err(RollbackError::ThinPoolUnhealthy(
            "Thin pool in protection mode".to_string(),
        ));
    }

    // Check reserve
    if !status.vg_capacity.reserve_maintained {
        return Err(RollbackError::InsufficientReserve(format!(
            "VG reserve not maintained: {}%",
            status.vg_capacity.reserve_percent
        )));
    }

    Ok(())
}

/// Deactivate origin filesystem (unmount if mounted).
async fn deactivate_origin_filesystem(snapshot: &SnapshotMetadata) -> Result<(), RollbackError> {
    // Check if origin is mounted
    let output = mark_system_backend::run_command(
        "findmnt",
        &[
            "--noheadings",
            "--source",
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.origin_lv),
        ],
    )?;

    if output.0 == 0 && !output.1.trim().is_empty() {
        // Origin is mounted, need to unmount
        // This should only happen in recovery environment
        let output = mark_system_backend::run_command(
            "umount",
            &[&format!("/dev/{}/{}", snapshot.vg_name, snapshot.origin_lv)],
        )?;
        if output.0 != 0 {
            return Err(RollbackError::FilesystemCheckFailed(format!(
                "Failed to unmount origin: {}",
                output.2
            )));
        }
    }

    // Deactivate the origin LV
    let output = mark_system_backend::run_command(
        "lvchange",
        &[
            "-an",
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.origin_lv),
        ],
    )?;
    if output.0 != 0 {
        return Err(RollbackError::VolumeStateMismatch(format!(
            "Failed to deactivate origin LV: {}",
            output.2
        )));
    }

    Ok(())
}

/// Execute LVM thin snapshot merge.
async fn merge_snapshot(snapshot: &SnapshotMetadata) -> Result<(), RollbackError> {
    // Use lvconvert --merge to merge the snapshot back into origin
    let output = mark_system_backend::run_command(
        "lvconvert",
        &[
            "--merge",
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.lv_name),
        ],
    )?;

    if output.0 != 0 {
        return Err(RollbackError::MergeFailed(format!(
            "lvconvert --merge failed: {}",
            output.2
        )));
    }

    // Wait for merge to complete (poll for completion)
    wait_for_merge_completion(snapshot).await?;

    Ok(())
}

/// Wait for LVM merge to complete.
async fn wait_for_merge_completion(snapshot: &SnapshotMetadata) -> Result<(), RollbackError> {
    let max_wait = Duration::from_secs(300); // 5 minutes max
    let poll_interval = Duration::from_secs(5);
    let start = std::time::Instant::now();

    while start.elapsed() < max_wait {
        // Check if snapshot LV still exists
        let output = mark_system_backend::run_command(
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

        // If LV no longer exists, merge is complete
        if output.0 != 0 || output.1.trim().is_empty() {
            return Ok(());
        }

        tokio::time::sleep(poll_interval).await;
    }

    Err(RollbackError::Timeout(
        "Merge did not complete within timeout".to_string(),
    ))
}

/// Verify post-merge state.
async fn verify_post_merge(snapshot: &SnapshotMetadata) -> Result<(), RollbackError> {
    // Verify origin LV exists and is active
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_attr",
            "--select",
            &format!(
                "vg_name={} && lv_name={}",
                snapshot.vg_name, snapshot.origin_lv
            ),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(RollbackError::VolumeStateMismatch(
            "Origin LV not found after merge".to_string(),
        ));
    }

    // Check it's active (not suspended)
    let attr = output.1.trim();
    if attr.chars().nth(4) == Some('s') {
        // suspended
        return Err(RollbackError::VolumeStateMismatch(
            "Origin LV is suspended after merge".to_string(),
        ));
    }

    // Verify filesystem integrity
    let output = mark_system_backend::run_command(
        "fsck.ext4",
        &[
            "-n", // read-only check
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.origin_lv),
        ],
    )?;

    if output.0 != 0 {
        return Err(RollbackError::FilesystemCheckFailed(format!(
            "Filesystem check failed: {}",
            output.2
        )));
    }

    Ok(())
}

/// Reactivate origin filesystem.
async fn reactivate_origin_filesystem(snapshot: &SnapshotMetadata) -> Result<(), RollbackError> {
    // Activate the origin LV
    let output = mark_system_backend::run_command(
        "lvchange",
        &[
            "-ay",
            &format!("/dev/{}/{}", snapshot.vg_name, snapshot.origin_lv),
        ],
    )?;

    if output.0 != 0 {
        return Err(RollbackError::VolumeStateMismatch(format!(
            "Failed to activate origin LV: {}",
            output.2
        )));
    }

    Ok(())
}

/// Get snapshot metadata.
async fn get_snapshot_metadata(snapshot_id: SnapshotId) -> Result<SnapshotMetadata, RollbackError> {
    mark_snapshot_manager::get_snapshot_metadata(snapshot_id)
        .map_err(|e| RollbackError::SnapshotValidation(e))
}

/// Get rollback operation status.
pub fn get_rollback_status(operation_id: Uuid) -> Option<RollbackOperation> {
    state_machine().get(operation_id)
}

/// Cancel a rollback operation.
pub fn cancel_rollback(operation_id: Uuid) -> Result<RollbackOperation, RollbackError> {
    state_machine().cancel(operation_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;
    use uuid::Uuid;

    fn valid_token() -> AuthorizationToken {
        AuthorizationToken {
            device_path: format!("/dev/{}", mark_lvm_allocation::VG_NAME),
            token: Uuid::new_v4().to_string(),
            expires_at: Some(Utc::now() + ChronoDuration::minutes(5)),
            operations: vec!["rollback".to_string()],
            plan_hash: "sha256:valid-rollback-plan".to_string(),
        }
    }

    #[test]
    fn test_state_machine_access() {
        let sm = state_machine();
        let op = sm.create(
            mark_snapshot_manager::SnapshotId::new(),
            valid_token(),
            "Test rollback".to_string(),
        );
        assert_eq!(op.state, RollbackState::Pending);
    }

    #[test]
    fn test_verify_authorization_accepts_valid_token() {
        assert!(verify_authorization(&valid_token(), mark_lvm_allocation::VG_NAME).is_ok());
    }

    #[test]
    fn test_verify_authorization_rejects_empty_token_and_plan_hash() {
        let mut blank_token = valid_token();
        blank_token.token = "   ".to_string();
        assert!(matches!(
            verify_authorization(&blank_token, mark_lvm_allocation::VG_NAME),
            Err(RollbackError::AuthorizationFailed(_))
        ));

        let mut blank_hash = valid_token();
        blank_hash.plan_hash = String::new();
        assert!(matches!(
            verify_authorization(&blank_hash, mark_lvm_allocation::VG_NAME),
            Err(RollbackError::AuthorizationFailed(_))
        ));
    }

    #[test]
    fn test_verify_authorization_rejects_device_vg_operation_and_expiry_violations() {
        let mut wrong_device = valid_token();
        wrong_device.device_path = "/dev/other-vg".to_string();
        assert!(matches!(
            verify_authorization(&wrong_device, mark_lvm_allocation::VG_NAME),
            Err(RollbackError::AuthorizationFailed(_))
        ));

        assert!(matches!(
            verify_authorization(&valid_token(), "unapproved-vg"),
            Err(RollbackError::AuthorizationFailed(_))
        ));

        let mut wrong_op = valid_token();
        wrong_op.operations = vec!["storage_execution".to_string()];
        assert!(matches!(
            verify_authorization(&wrong_op, mark_lvm_allocation::VG_NAME),
            Err(RollbackError::AuthorizationFailed(_))
        ));

        let mut expired = valid_token();
        expired.expires_at = Some(Utc::now() - ChronoDuration::seconds(1));
        assert!(matches!(
            verify_authorization(&expired, mark_lvm_allocation::VG_NAME),
            Err(RollbackError::AuthorizationFailed(_))
        ));
    }

    #[tokio::test]
    async fn test_execute_rollback_rejects_unauthorized_token_fail_closed() {
        let mut unauthorized = valid_token();
        unauthorized.operations.clear();

        let err = execute_rollback(
            SnapshotId::new(),
            unauthorized,
            "Unauthorized attempt".to_string(),
        )
        .await
        .expect_err("unauthorized rollback execution must fail closed");
        assert!(matches!(err, RollbackError::AuthorizationFailed(_)));
    }

    #[tokio::test]
    async fn test_execute_rollback_phases_rejects_expired_token_fail_closed() {
        let mut expired = valid_token();
        expired.expires_at = Some(Utc::now() - ChronoDuration::seconds(10));

        let op = state_machine().create(
            SnapshotId::new(),
            expired,
            "Expired direct phase execution".to_string(),
        );
        let op_id = op.operation_id;

        let err = execute_rollback_phases(op)
            .await
            .expect_err("expired rollback operation must fail closed");
        assert!(matches!(err, RollbackError::AuthorizationFailed(_)));
        // Operation must not have transitioned out of Pending.
        assert_eq!(
            state_machine().get(op_id).map(|o| o.state),
            Some(RollbackState::Pending)
        );
    }
}
