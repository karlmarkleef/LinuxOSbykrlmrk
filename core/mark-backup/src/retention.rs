//! Retention policy management.

use crate::config::RetentionSettings;
use crate::credentials::CompositeCredentialProvider;
use crate::error::{BackupError, BackupResult};
use crate::output::OutputHandler;
use crate::repository::{RepositoryManager, RetentionPolicy, SnapshotInfo};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Retention planner for previewing and applying retention policies.
pub struct RetentionPlanner {
    pub config: RetentionSettings,
    pub repository: RepositoryManager,
}

impl RetentionPlanner {
    pub fn new(config: RetentionSettings, repository: RepositoryManager) -> Self {
        Self { config, repository }
    }

    /// Plan retention operations (dry-run).
    pub async fn plan(&self, output: &OutputHandler) -> BackupResult<RetentionPlan> {
        output.message("Planning retention operations...");

        // Get all snapshots
        let snapshots = self.repository.list_snapshots(output).await?;

        // Classify snapshots by time
        let classified = self.classify_snapshots(&snapshots);

        // Determine which snapshots would be kept/removed
        let (kept, removed) = self.apply_retention_policy(&classified);

        let plan = RetentionPlan {
            total_snapshots: snapshots.len(),
            kept_snapshots: kept.len(),
            removed_snapshots: removed.len(),
            kept,
            removed,
            policy: RetentionPolicySummary {
                keep_daily: self.config.keep_daily,
                keep_weekly: self.config.keep_weekly,
                keep_monthly: self.config.keep_monthly,
                keep_yearly: self.config.keep_yearly,
                prune: self.config.prune,
                protected_tags: self.config.protected_tags.clone(),
            },
        };

        output.message(&format!(
            "Retention plan: {} total, {} kept, {} removed",
            plan.total_snapshots, plan.kept_snapshots, plan.removed_snapshots
        ));

        Ok(plan)
    }

    /// Apply retention policy (with optional dry-run).
    pub async fn apply(
        &self,
        output: &OutputHandler,
        dry_run: bool,
    ) -> BackupResult<RetentionResult> {
        output.message(&format!(
            "Applying retention policy (dry_run={})...",
            dry_run
        ));

        let policy: RetentionPolicy = (&self.config).into();
        let removed = self.repository.forget(output, &policy, dry_run).await?;

        let pruned = if self.config.prune && !dry_run {
            self.repository.prune(output).await?;
            true
        } else {
            false
        };

        Ok(RetentionResult {
            success: true,
            dry_run,
            snapshots_removed: removed.len(),
            pruned,
            removed_snapshots: removed,
        })
    }

    /// Classify snapshots by time period.
    fn classify_snapshots(&self, snapshots: &[SnapshotInfo]) -> ClassifiedSnapshots {
        let mut daily = HashMap::new();
        let mut weekly = HashMap::new();
        let mut monthly = HashMap::new();
        let mut yearly = HashMap::new();
        let mut protected = Vec::new();

        for snapshot in snapshots {
            // Check if protected
            let is_protected = snapshot
                .tags
                .iter()
                .any(|tag| self.config.protected_tags.contains(tag));

            if is_protected {
                protected.push(snapshot.clone());
                continue;
            }

            // Parse timestamp
            if let Ok(dt) = DateTime::parse_from_rfc3339(&snapshot.time) {
                let dt = dt.with_timezone(&Utc);
                let date = dt.date_naive();

                // Daily key: YYYY-MM-DD
                let daily_key = date.format("%Y-%m-%d").to_string();
                daily
                    .entry(daily_key)
                    .or_insert_with(Vec::new)
                    .push(snapshot.clone());

                // Weekly key: YYYY-WW (ISO week)
                let week = date.iso_week();
                let weekly_key = format!("{}-W{:02}", week.year(), week.week());
                weekly
                    .entry(weekly_key)
                    .or_insert_with(Vec::new)
                    .push(snapshot.clone());

                // Monthly key: YYYY-MM
                let monthly_key = date.format("%Y-%m").to_string();
                monthly
                    .entry(monthly_key)
                    .or_insert_with(Vec::new)
                    .push(snapshot.clone());

                // Yearly key: YYYY
                let yearly_key = date.format("%Y").to_string();
                yearly
                    .entry(yearly_key)
                    .or_insert_with(Vec::new)
                    .push(snapshot.clone());
            }
        }

        ClassifiedSnapshots {
            daily,
            weekly,
            monthly,
            yearly,
            protected,
        }
    }

    /// Apply retention policy to classified snapshots.
    fn apply_retention_policy(
        &self,
        classified: &ClassifiedSnapshots,
    ) -> (Vec<SnapshotInfo>, Vec<SnapshotInfo>) {
        let mut kept = Vec::new();
        let mut removed = Vec::new();

        // Always keep protected snapshots
        for snapshot in &classified.protected {
            kept.push(snapshot.clone());
        }

        // Keep last N daily snapshots
        let mut daily_keys: Vec<_> = classified.daily.keys().cloned().collect();
        daily_keys.sort();
        daily_keys.reverse(); // Newest first

        for (i, key) in daily_keys.iter().enumerate() {
            if i < self.config.keep_daily as usize {
                if let Some(snapshots) = classified.daily.get(key) {
                    // Keep the latest snapshot of each day
                    kept.push(snapshots[0].clone());
                }
            } else {
                if let Some(snapshots) = classified.daily.get(key) {
                    removed.extend(snapshots.iter().cloned());
                }
            }
        }

        // Keep last N weekly snapshots
        let mut weekly_keys: Vec<_> = classified.weekly.keys().cloned().collect();
        weekly_keys.sort();
        weekly_keys.reverse();

        for (i, key) in weekly_keys.iter().enumerate() {
            if i < self.config.keep_weekly as usize {
                if let Some(snapshots) = classified.weekly.get(key) {
                    // Keep the latest snapshot of each week
                    let snapshot = snapshots[0].clone();
                    if !kept.iter().any(|k| k.id == snapshot.id) {
                        kept.push(snapshot);
                    }
                }
            } else {
                if let Some(snapshots) = classified.weekly.get(key) {
                    for snapshot in snapshots {
                        if !removed.iter().any(|r| r.id == snapshot.id) {
                            removed.push(snapshot.clone());
                        }
                    }
                }
            }
        }

        // Keep last N monthly snapshots
        let mut monthly_keys: Vec<_> = classified.monthly.keys().cloned().collect();
        monthly_keys.sort();
        monthly_keys.reverse();

        for (i, key) in monthly_keys.iter().enumerate() {
            if i < self.config.keep_monthly as usize {
                if let Some(snapshots) = classified.monthly.get(key) {
                    let snapshot = snapshots[0].clone();
                    if !kept.iter().any(|k| k.id == snapshot.id) {
                        kept.push(snapshot);
                    }
                }
            } else {
                if let Some(snapshots) = classified.monthly.get(key) {
                    for snapshot in snapshots {
                        if !removed.iter().any(|r| r.id == snapshot.id) {
                            removed.push(snapshot.clone());
                        }
                    }
                }
            }
        }

        // Keep last N yearly snapshots
        if self.config.keep_yearly > 0 {
            let mut yearly_keys: Vec<_> = classified.yearly.keys().cloned().collect();
            yearly_keys.sort();
            yearly_keys.reverse();

            for (i, key) in yearly_keys.iter().enumerate() {
                if i < self.config.keep_yearly as usize {
                    if let Some(snapshots) = classified.yearly.get(key) {
                        let snapshot = snapshots[0].clone();
                        if !kept.iter().any(|k| k.id == snapshot.id) {
                            kept.push(snapshot);
                        }
                    }
                } else {
                    if let Some(snapshots) = classified.yearly.get(key) {
                        for snapshot in snapshots {
                            if !removed.iter().any(|r| r.id == snapshot.id) {
                                removed.push(snapshot.clone());
                            }
                        }
                    }
                }
            }
        }

        (kept, removed)
    }
}

/// Classified snapshots by time period.
#[derive(Debug)]
struct ClassifiedSnapshots {
    daily: HashMap<String, Vec<SnapshotInfo>>,
    weekly: HashMap<String, Vec<SnapshotInfo>>,
    monthly: HashMap<String, Vec<SnapshotInfo>>,
    yearly: HashMap<String, Vec<SnapshotInfo>>,
    protected: Vec<SnapshotInfo>,
}

/// Retention plan result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionPlan {
    pub total_snapshots: usize,
    pub kept_snapshots: usize,
    pub removed_snapshots: usize,
    pub kept: Vec<SnapshotInfo>,
    pub removed: Vec<SnapshotInfo>,
    pub policy: RetentionPolicySummary,
}

/// Retention policy summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionPolicySummary {
    pub keep_daily: u32,
    pub keep_weekly: u32,
    pub keep_monthly: u32,
    pub keep_yearly: u32,
    pub prune: bool,
    pub protected_tags: Vec<String>,
}

/// Retention application result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionResult {
    pub success: bool,
    pub dry_run: bool,
    pub snapshots_removed: usize,
    pub pruned: bool,
    pub removed_snapshots: Vec<String>,
}

/// Retention manager for scheduled operations.
pub struct RetentionManager {
    pub planner: RetentionPlanner,
}

impl RetentionManager {
    pub fn new(config: RetentionSettings, repository: RepositoryManager) -> Self {
        Self {
            planner: RetentionPlanner::new(config, repository),
        }
    }

    /// Run scheduled retention (called by systemd timer).
    pub async fn run_scheduled(&self, output: &OutputHandler) -> BackupResult<RetentionResult> {
        output.message("Running scheduled retention...");

        // First plan
        let plan = self.planner.plan(output).await?;

        // Check if anything would be removed
        if plan.removed_snapshots == 0 {
            output.message("No snapshots to remove");
            return Ok(RetentionResult {
                success: true,
                dry_run: false,
                snapshots_removed: 0,
                pruned: false,
                removed_snapshots: vec![],
            });
        }

        // Apply retention
        self.planner.apply(output, false).await
    }

    /// Preview retention without applying.
    pub async fn preview(&self, output: &OutputHandler) -> BackupResult<RetentionPlan> {
        self.planner.plan(output).await
    }

    /// Apply retention policy (with optional dry-run).
    pub async fn apply(
        &self,
        output: &OutputHandler,
        dry_run: bool,
    ) -> BackupResult<RetentionResult> {
        self.planner.apply(output, dry_run).await
    }
}
