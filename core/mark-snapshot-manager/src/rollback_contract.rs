//! Rollback Orchestrator contract for Milestone 4.6 integration.
//!
//! This module defines the stable interface between the Snapshot Manager (4.5)
//! and the Rollback Orchestrator (4.6). The Snapshot Manager prepares and
//! validates rollback requests; the Rollback Orchestrator executes them.

use super::metadata::*;
use super::recovery::*;
use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use mark_storage_backend::AuthorizationToken;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Rollback Orchestrator Contract Types
// ---------------------------------------------------------------------------

/// Request to validate a snapshot as a rollback candidate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateRollbackCandidateRequest {
    pub snapshot_id: SnapshotId,
}

/// Response from rollback candidate validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateRollbackCandidateResponse {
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

/// Request to get all rollback candidates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetRollbackCandidatesRequest {
    pub include_pre_update: bool,
    pub include_post_update: bool,
    pub include_last_known_good: bool,
    pub include_manual: bool,
}

/// Response with rollback candidates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetRollbackCandidatesResponse {
    pub candidates: Vec<RollbackCandidateInfo>,
}

/// Simplified rollback candidate info for 4.6.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackCandidateInfo {
    pub snapshot_id: SnapshotId,
    pub name: String,
    pub kind: SnapshotKind,
    pub created_at: DateTime<Utc>,
    pub size_bytes: u64,
    pub consistency: SnapshotConsistency,
    pub health: SnapshotHealth,
    pub is_last_known_good: bool,
    pub is_pre_update: bool,
    pub is_post_update: bool,
    pub estimated_recovery_time_secs: u64,
}

/// Request to prepare a rollback request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrepareRollbackRequestRequest {
    pub snapshot_id: SnapshotId,
    pub authorization_token: AuthorizationToken,
    pub reason: String,
}

/// Response with prepared rollback request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrepareRollbackRequestResponse {
    pub request: RollbackRequest,
}

/// Request to submit a rollback for execution (4.6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitRollbackRequestRequest {
    pub request: RollbackRequest,
}

/// Response from submitting rollback request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitRollbackRequestResponse {
    pub operation_id: Uuid,
    pub status: RollbackStatus,
}

/// Request to get rollback operation status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetRollbackStatusRequest {
    pub operation_id: Uuid,
}

/// Response with rollback operation status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetRollbackStatusResponse {
    pub operation_id: Uuid,
    pub status: RollbackStatus,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
    pub progress_percent: Option<u8>,
}

/// Request to cancel a rollback operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelRollbackRequest {
    pub operation_id: Uuid,
}

/// Response from canceling rollback.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelRollbackResponse {
    pub success: bool,
    pub message: String,
}

/// Request to get rollback operation details.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetRollbackOperationRequest {
    pub operation_id: Uuid,
}

/// Response with rollback operation details.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetRollbackOperationResponse {
    pub operation: RollbackOperationDetails,
}

/// Detailed rollback operation info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackOperationDetails {
    pub operation_id: Uuid,
    pub request: RollbackRequest,
    pub status: RollbackStatus,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
    pub progress_percent: Option<u8>,
    pub steps_completed: Vec<String>,
    pub steps_pending: Vec<String>,
}

/// Interface trait for Rollback Orchestrator (to be implemented in 4.6).
#[async_trait::async_trait]
pub trait RollbackOrchestrator: Send + Sync {
    /// Validate a snapshot as a rollback candidate.
    async fn validate_candidate(
        &self,
        request: ValidateRollbackCandidateRequest,
    ) -> Result<ValidateRollbackCandidateResponse, SnapshotError>;

    /// Get all valid rollback candidates.
    async fn get_candidates(
        &self,
        request: GetRollbackCandidatesRequest,
    ) -> Result<GetRollbackCandidatesResponse, SnapshotError>;

    /// Prepare a rollback request for execution.
    async fn prepare_request(
        &self,
        request: PrepareRollbackRequestRequest,
    ) -> Result<PrepareRollbackRequestResponse, SnapshotError>;

    /// Submit a rollback request for execution.
    async fn submit_request(
        &self,
        request: SubmitRollbackRequestRequest,
    ) -> Result<SubmitRollbackRequestResponse, SnapshotError>;

    /// Get status of a rollback operation.
    async fn get_status(
        &self,
        request: GetRollbackStatusRequest,
    ) -> Result<GetRollbackStatusResponse, SnapshotError>;

    /// Cancel a rollback operation.
    async fn cancel(
        &self,
        request: CancelRollbackRequest,
    ) -> Result<CancelRollbackResponse, SnapshotError>;

    /// Get detailed rollback operation info.
    async fn get_operation(
        &self,
        request: GetRollbackOperationRequest,
    ) -> Result<GetRollbackOperationResponse, SnapshotError>;
}

/// Error types for rollback orchestrator.
#[derive(Debug, Error)]
pub enum RollbackOrchestratorError {
    #[error("Invalid snapshot ID: {0}")]
    InvalidSnapshotId(String),

    #[error("Snapshot not found: {0}")]
    SnapshotNotFound(String),

    #[error("Invalid authorization token")]
    InvalidAuthorization,

    #[error("Validation failed: {0}")]
    ValidationFailed(String),

    #[error("Rollback operation not found: {0}")]
    OperationNotFound(String),

    #[error("Rollback operation already in progress: {0}")]
    OperationInProgress(String),

    #[error("Rollback operation cannot be cancelled: {0}")]
    CannotCancel(String),

    #[error("Internal error: {0}")]
    Internal(String),
}

/// Trait for snapshot manager to provide rollback data to 4.6.
#[async_trait::async_trait]
pub trait SnapshotManagerForRollback: Send + Sync {
    /// Get snapshot metadata by ID.
    async fn get_snapshot(
        &self,
        snapshot_id: SnapshotId,
    ) -> Result<SnapshotMetadata, SnapshotError>;

    /// List all snapshots matching filter.
    async fn list_snapshots(
        &self,
        filter: SnapshotFilter,
    ) -> Result<Vec<SnapshotMetadata>, SnapshotError>;

    /// Get thin pool status.
    async fn get_thin_pool_status(&self) -> Result<ThinPoolSummary, SnapshotError>;

    /// Get VG capacity.
    async fn get_vg_capacity(&self) -> Result<VgSummary, SnapshotError>;

    /// Validate rollback candidate.
    async fn validate_candidate(
        &self,
        snapshot_id: SnapshotId,
    ) -> Result<RollbackValidation, SnapshotError>;
}

// ---------------------------------------------------------------------------
// Contract Version
// ---------------------------------------------------------------------------

/// Contract version for compatibility checking.
pub const ROLLBACK_CONTRACT_VERSION: &str = "1.0.0";

/// Get contract version.
pub fn contract_version() -> &'static str {
    ROLLBACK_CONTRACT_VERSION
}

// ---------------------------------------------------------------------------
// Integration Helper Functions
// ---------------------------------------------------------------------------

/// Convert internal recovery candidate to 4.6 candidate info.
pub fn to_candidate_info(candidate: &RecoveryCandidate) -> RollbackCandidateInfo {
    RollbackCandidateInfo {
        snapshot_id: candidate.snapshot.id,
        name: candidate.snapshot.name.clone(),
        kind: candidate.snapshot.kind,
        created_at: candidate.snapshot.created_at,
        size_bytes: candidate.snapshot.size_bytes,
        consistency: candidate.snapshot.consistency,
        health: candidate.snapshot.health,
        is_last_known_good: candidate.is_last_known_good,
        is_pre_update: candidate.is_pre_update,
        is_post_update: candidate.is_post_update,
        estimated_recovery_time_secs: candidate.estimated_recovery_time_secs,
    }
}

/// Convert internal validation to 4.6 validation response.
pub fn to_validation_response(validation: RollbackValidation) -> ValidateRollbackCandidateResponse {
    ValidateRollbackCandidateResponse {
        valid: validation.valid,
        snapshot_health_ok: validation.snapshot_health_ok,
        origin_lv_matches: validation.origin_lv_matches,
        vg_pool_identity_ok: validation.vg_pool_identity_ok,
        reserve_maintained: validation.reserve_maintained,
        thin_pool_healthy: validation.thin_pool_healthy,
        snapshot_not_referenced_by_rollback: validation.snapshot_not_referenced_by_rollback,
        errors: validation.errors,
        warnings: validation.warnings,
    }
}

/// Convert internal candidates to 4.6 candidate list.
pub fn to_candidates_response(candidates: Vec<RecoveryCandidate>) -> GetRollbackCandidatesResponse {
    GetRollbackCandidatesResponse {
        candidates: candidates.iter().map(to_candidate_info).collect(),
    }
}

// ---------------------------------------------------------------------------
// Public API Functions (for lib.rs re-export)
// ---------------------------------------------------------------------------

/// Validate a snapshot as a rollback candidate.
pub async fn validate_rollback_candidate(
    snapshot_id: SnapshotId,
) -> Result<RollbackValidation, SnapshotError> {
    let snapshot = get_snapshot_metadata(snapshot_id)?;
    super::recovery::validate_rollback_candidate(snapshot_id)
}

/// Get all valid rollback candidates.
pub async fn get_rollback_candidates() -> Result<Vec<RollbackCandidate>, SnapshotError> {
    super::recovery::get_rollback_candidates()
}

/// Prepare a rollback request for Milestone 4.6 execution.
pub fn prepare_rollback_request(
    snapshot_id: SnapshotId,
    authorization_token: AuthorizationToken,
    reason: String,
) -> Result<RollbackRequest, SnapshotError> {
    // Validate the snapshot
    let validation = super::recovery::validate_rollback_candidate(snapshot_id)?;
    if !validation.valid {
        return Err(SnapshotError::RollbackValidationFailed(
            validation.errors.join("; "),
        ));
    }

    // Verify authorization token matches the target
    if authorization_token.device_path != format!("/dev/{}", crate::types::VG_NAME_CONST) {
        return Err(SnapshotError::AuthorizationRequired);
    }

    Ok(RollbackRequest {
        request_id: Uuid::new_v4(),
        snapshot_id,
        authorization_token,
        reason,
        requested_at: chrono::Utc::now(),
        validation,
    })
}

/// Submit rollback request to Milestone 4.6 (placeholder for integration).
pub async fn submit_rollback_request(_request: RollbackRequest) -> Result<Uuid, SnapshotError> {
    // In Milestone 4.6, this will call the Rollback Orchestrator
    // For now, return a placeholder operation ID
    Ok(Uuid::new_v4())
}

/// Get rollback operation status (placeholder for 4.6 integration).
pub async fn get_rollback_status(_operation_id: Uuid) -> Result<RollbackStatus, SnapshotError> {
    // In Milestone 4.6, this will query the Rollback Orchestrator
    Ok(RollbackStatus::Pending)
}
