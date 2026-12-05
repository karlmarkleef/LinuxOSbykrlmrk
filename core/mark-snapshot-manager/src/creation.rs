//! Snapshot creation workflow.

use super::metadata::*;
use super::types::*;
use super::validation::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use mark_lvm_allocation::{LV_ROOT, THIN_POOL_NAME, VG_NAME};
use mark_storage_backend::{ensure_dir, run_command};
use mark_thin_pool_monitor::{
    MonitoringPolicy, SnapshotPressure, ThinPoolHealth, UsageLevel, collect_status,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Snapshot Creation
// ---------------------------------------------------------------------------

/// Create a snapshot with the given request.
pub async fn create_snapshot(
    request: SnapshotCreateRequest,
) -> Result<SnapshotCreateResult, SnapshotError> {
    // Validate request
    request.validate()?;

    // Validate prerequisites (dry-run or real)
    if !request.dry_run {
        validate_snapshot_creation_prerequisites(&request).await?;
    } else {
        // For dry-run, just validate without checking pool pressure
        validate_snapshot_creation_prerequisites_dry_run(&request).await?;
    }

    // Check thin pool pressure
    if !request.dry_run {
        let policy = MonitoringPolicy::default();
        let status = collect_status(&policy)?;
        if !status.pool_usage.allows_snapshot_creation() {
            return Err(SnapshotError::PoolPressure(format!(
                "Thin pool pressure: {:?}",
                status.snapshot_pressure
            )));
        }
    }

    // Generate snapshot name
    let timestamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let snapshot_name = match request.kind {
        SnapshotKind::PreUpdate => format!(
            "{}-pre-{}-{}",
            AUTO_SNAPSHOT_PREFIX,
            request
                .update_transaction_id
                .as_deref()
                .unwrap_or("unknown"),
            timestamp
        ),
        SnapshotKind::PostUpdate => format!(
            "{}-post-{}-{}",
            AUTO_SNAPSHOT_PREFIX,
            request
                .update_transaction_id
                .as_deref()
                .unwrap_or("unknown"),
            timestamp
        ),
        SnapshotKind::Hourly => format!("{}-hourly-{}", AUTO_SNAPSHOT_PREFIX, timestamp),
        SnapshotKind::Daily => format!("{}-daily-{}", AUTO_SNAPSHOT_PREFIX, timestamp),
        SnapshotKind::Weekly => format!("{}-weekly-{}", AUTO_SNAPSHOT_PREFIX, timestamp),
        SnapshotKind::Monthly => format!("{}-monthly-{}", AUTO_SNAPSHOT_PREFIX, timestamp),
        SnapshotKind::Manual => format!("{}-{}", MANUAL_SNAPSHOT_PREFIX, timestamp),
        SnapshotKind::RecoveryCheckpoint => format!("{}-{}", RECOVERY_CHECKPOINT_PREFIX, timestamp),
        SnapshotKind::LastKnownGood => format!("{}-{}", LAST_KNOWN_GOOD_PREFIX, timestamp),
        SnapshotKind::PreUpdate => format!("{}-pre-{}", PRE_UPDATE_PREFIX, timestamp), // handled above
        SnapshotKind::PostUpdate => format!("{}-post-{}", POST_UPDATE_PREFIX, timestamp), // handled above
    };

    // Sanitize snapshot name
    let snapshot_name = sanitize_snapshot_name(&snapshot_name);
    let lv_name = format!("snap-{}", snapshot_name);

    // Determine consistency level
    let consistency = request.consistency.unwrap_or_else(|| {
        if request.kind.is_automatic() {
            SnapshotConsistency::FilesystemQuiesced
        } else {
            SnapshotConsistency::CrashConsistent
        }
    });

    // Execute pre-snapshot hooks
    let (hooks_executed, hooks_failed) = if !request.dry_run && !request.quiesce_hooks.is_empty() {
        execute_quiesce_hooks(&request.quiesce_hooks).await
    } else {
        (Vec::new(), Vec::new())
    };

    // Create the LVM thin snapshot
    let (state, lv_size, warnings) = if request.dry_run {
        (
            SnapshotState::Created,
            0u64,
            vec!["DRY RUN: snapshot would be created".to_string()],
        )
    } else {
        create_lvm_snapshot(&lv_name, &request).await?
    };

    // Get pool usage at creation time
    let (pool_data_percent, pool_metadata_percent) = if !request.dry_run {
        get_pool_usage_percent().await?
    } else {
        (0, 0)
    };

    // Create result
    let result = SnapshotCreateResult {
        snapshot_id: SnapshotId::new(),
        snapshot_name: snapshot_name.clone(),
        lv_name,
        origin_lv: LV_ROOT_CONST.to_string(),
        vg_name: VG_NAME_CONST.to_string(),
        pool_name: THIN_POOL_NAME_CONST.to_string(),
        kind: request.kind,
        state,
        consistency,
        created_at: Utc::now(),
        origin_size_bytes: 0, // Will be filled by caller
        pool_data_percent_at_creation: pool_data_percent,
        pool_metadata_percent_at_creation: pool_metadata_percent,
        mai_checkpoint_created: false,
        mai_checkpoint_id: None,
        consistency_hooks_executed: hooks_executed,
        consistency_hooks_failed: hooks_failed,
        dry_run: request.dry_run,
        warnings,
    };

    // Handle MAI checkpoint if requested
    if request.mai_checkpoint_requested && !request.dry_run {
        // This would call the MAI integration
        // For now, just note it
    }

    // Save metadata
    let mut metadata = create_metadata_from_result(&result, &request);
    if !request.dry_run {
        update_metadata_after_creation(&mut metadata, 0, 0, 0);
    }
    save_snapshot_metadata(&metadata)?;

    Ok(result)
}

/// Validate snapshot creation prerequisites for real execution.
async fn validate_snapshot_creation_prerequisites(
    request: &SnapshotCreateRequest,
) -> Result<(), SnapshotError> {
    // Validate VG and pool identity
    let output = mark_system_backend::run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            &format!("vg_name={}", VG_NAME_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != VG_NAME_CONST {
        return Err(SnapshotError::VgIdentityMismatch {
            expected: VG_NAME_CONST.to_string(),
            found: output.1.trim().to_string(),
        });
    }

    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            &format!(
                "vg_name={} && pool_lv={}",
                VG_NAME_CONST, THIN_POOL_NAME_CONST
            ),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != THIN_POOL_NAME_CONST {
        return Err(SnapshotError::PoolIdentityMismatch {
            expected: THIN_POOL_NAME_CONST.to_string(),
            found: output.1.trim().to_string(),
        });
    }

    // Check origin LV exists
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_name",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(SnapshotError::OriginNotFound(LV_ROOT_CONST.to_string()));
    }

    // Check origin is thin
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_attr",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 != 0 || !output.1.trim().starts_with('V') {
        return Err(SnapshotError::InvalidArgument(format!(
            "Origin LV {} is not a thin LV",
            LV_ROOT_CONST
        )));
    }

    // Check filesystem is ext4
    let output = mark_system_backend::run_command(
        "blkid",
        &[
            "-s",
            "TYPE",
            "-o",
            "value",
            &format!("/dev/{}/{}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != "ext4" {
        return Err(SnapshotError::InvalidArgument(format!(
            "Origin LV filesystem is not ext4: {}",
            output.1.trim()
        )));
    }

    // Check thin pool pressure
    let policy = MonitoringPolicy::default();
    let status = collect_status(&policy)?;
    if !status.pool_usage.allows_snapshot_creation() {
        return Err(SnapshotError::PoolPressure(format!(
            "Thin pool pressure: {:?}",
            status.snapshot_pressure
        )));
    }

    // Check VG reserve
    if !status.vg_capacity.reserve_maintained {
        return Err(SnapshotError::ReserveViolation {
            needed: VG_RESERVE_MIN_PERCENT_CONST,
            available: status.vg_capacity.reserve_percent,
        });
    }

    Ok(())
}

/// Validate snapshot creation prerequisites for dry-run.
async fn validate_snapshot_creation_prerequisites_dry_run(
    request: &SnapshotCreateRequest,
) -> Result<(), SnapshotError> {
    // Just validate VG and pool identity without checking pressure
    let output = mark_system_backend::run_command(
        "vgs",
        &[
            "--noheadings",
            "-o",
            "vg_name",
            "--select",
            &format!("vg_name={}", VG_NAME_CONST),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != VG_NAME_CONST {
        return Err(SnapshotError::VgIdentityMismatch {
            expected: VG_NAME_CONST.to_string(),
            found: output.1.trim().to_string(),
        });
    }

    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "pool_lv",
            "--select",
            &format!(
                "vg_name={} && pool_lv={}",
                VG_NAME_CONST, THIN_POOL_NAME_CONST
            ),
        ],
    )?;
    if output.0 != 0 || output.1.trim() != THIN_POOL_NAME_CONST {
        return Err(SnapshotError::PoolIdentityMismatch {
            expected: THIN_POOL_NAME_CONST.to_string(),
            found: output.1.trim().to_string(),
        });
    }

    Ok(())
}

/// Sanitize snapshot name to be valid for LVM.
fn sanitize_snapshot_name(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // Truncate to max length
    if sanitized.len() > MAX_SNAPSHOT_NAME_LENGTH {
        sanitized[..MAX_SNAPSHOT_NAME_LENGTH].to_string()
    } else {
        sanitized
    }
}

/// Execute quiesce hooks before snapshot.
async fn execute_quiesce_hooks(hooks: &[String]) -> (Vec<String>, Vec<String>) {
    let mut executed = Vec::new();
    let mut failed = Vec::new();

    for hook in hooks {
        let output = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(hook)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await;

        match output {
            Ok(output) if output.status.success() => {
                executed.push(hook.clone());
            }
            Ok(output) => {
                failed.push(format!(
                    "{} (exit {}): {}",
                    hook,
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            Err(e) => {
                failed.push(format!("{} (error: {})", hook, e));
            }
        }
    }

    (executed, failed)
}

/// Create LVM thin snapshot.
async fn create_lvm_snapshot(
    lv_name: &str,
    request: &SnapshotCreateRequest,
) -> Result<(SnapshotState, u64, Vec<String>), SnapshotError> {
    let output = mark_system_backend::run_command(
        "lvcreate",
        &[
            "--snapshot",
            "--name",
            lv_name,
            &format!("{}/{}", VG_NAME_CONST, LV_ROOT_CONST),
        ],
    )?;

    if output.0 != 0 {
        return Err(SnapshotError::LvmCommandFailedWithDetails {
            command: format!(
                "lvcreate --snapshot --name {} {}/{}",
                lv_name, VG_NAME_CONST, LV_ROOT_CONST
            ),
            details: output.2,
        });
    }

    // Get the size of the newly created snapshot
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "--units",
            "b",
            "-o",
            "lv_size",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, lv_name),
        ],
    )?;

    let size_bytes = if output.0 == 0 && !output.1.trim().is_empty() {
        output
            .1
            .trim()
            .trim_end_matches('B')
            .parse::<u64>()
            .unwrap_or(0)
    } else {
        0
    };

    Ok((SnapshotState::Created, size_bytes, Vec::new()))
}

/// Get current pool usage percentages.
async fn get_pool_usage_percent() -> Result<(u8, u8), SnapshotError> {
    let output = mark_system_backend::run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "data_percent,metadata_percent",
            "--select",
            &format!(
                "vg_name={} && pool_lv={}",
                VG_NAME_CONST, THIN_POOL_NAME_CONST
            ),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Err(SnapshotError::InvalidLvmOutput(
            "failed to get pool percentages".to_string(),
        ));
    }

    let parts: Vec<&str> = output.1.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return Err(SnapshotError::InvalidLvmOutput(
            "unexpected pool percentage output".to_string(),
        ));
    }

    let data_percent = parts[0]
        .trim_end_matches('%')
        .parse::<u8>()
        .map_err(|_| SnapshotError::InvalidLvmOutput("failed to parse data_percent".to_string()))?;
    let metadata_percent = parts[1].trim_end_matches('%').parse::<u8>().map_err(|_| {
        SnapshotError::InvalidLvmOutput("failed to parse metadata_percent".to_string())
    })?;

    Ok((data_percent, metadata_percent))
}

/// Validate snapshot creation (public API).
pub async fn validate_snapshot_creation(
    request: &SnapshotCreateRequest,
) -> Result<(), SnapshotError> {
    request.validate()?;
    validate_snapshot_creation_prerequisites(request).await
}

/// Validate snapshot creation for dry-run.
pub async fn validate_snapshot_creation_dry_run(
    request: &SnapshotCreateRequest,
) -> Result<(), SnapshotError> {
    request.validate()?;
    validate_snapshot_creation_prerequisites_dry_run(request).await
}
