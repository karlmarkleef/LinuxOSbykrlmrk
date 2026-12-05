# Retention Policy Details (Milestone 4.8)

## Overview

This document provides detailed technical specifications for the retention policy implementation in the Mark Linux Restic backup subsystem.

## Policy Configuration

### Default Values

```toml
[retention]
keep_daily = 14
keep_weekly = 8
keep_monthly = 12
keep_yearly = 0
prune = true
protected_tags = [
    "manual",
    "recovery-checkpoint",
    "last-known-good",
    "pre-update",
    "mai-checkpoint"
]
```

### Policy Engine

The retention planner classifies snapshots by time period and applies the policy:

1. **Classify** snapshots into daily/weekly/monthly/yearly buckets
2. **Identify** protected snapshots (by tags)
3. **Select** snapshots to keep per policy
4. **Plan** removals
5. **Execute** forget + prune (or dry-run)

## Algorithm Details

### Snapshot Classification

```rust
fn classify_snapshots(&self, snapshots: &[SnapshotInfo]) -> ClassifiedSnapshots {
    let mut daily = HashMap::new();
    let mut weekly = HashMap::new();
    let mut monthly = HashMap::new();
    let mut yearly = HashMap::new();
    let mut protected = Vec::new();

    for snapshot in snapshots {
        // Check if protected by tags
        let is_protected = snapshot.tags.iter().any(|tag| {
            self.config.protected_tags.contains(tag)
        });

        if is_protected {
            protected.push(snapshot.clone());
            continue;
        }

        // Parse timestamp
        if let Ok(dt) = DateTime::parse_from_rfc3339(&snapshot.time) {
            let date = dt.date_naive();

            // Daily key: YYYY-MM-DD
            let daily_key = date.format("%Y-%m-%d").to_string();
            daily.entry(daily_key).or_insert_with(Vec::new).push(snapshot.clone());

            // Weekly key: YYYY-WW (ISO week)
            let week = date.iso_week();
            let weekly_key = format!("{}-W{:02}", week.year(), week.week());
            weekly.entry(weekly_key).or_insert_with(Vec::new).push(snapshot.clone());

            // Monthly key: YYYY-MM
            let monthly_key = date.format("%Y-%m").to_string();
            monthly.entry(monthly_key).or_insert_with(Vec::new).push(snapshot.clone());

            // Yearly key: YYYY
            let yearly_key = date.format("%Y").to_string();
            yearly.entry(yearly_key).or_insert_with(Vec::new).push(snapshot.clone());
        }
    }

    ClassifiedSnapshots {
        daily, weekly, monthly, yearly, protected
    }
}
```

### Retention Application

```rust
fn apply_retention_policy(&self, classified: &ClassifiedSnapshots) -> (Vec<SnapshotInfo>, Vec<SnapshotInfo>) {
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
```

## Protected Tag Logic

### Tag Definitions

| Tag | When Applied | Protection Duration |
|-----|--------------|---------------------|
| `manual` | User-initiated backup | Forever |
| `recovery-checkpoint` | Recovery environment checkpoint | Forever |
| `last-known-good` | Promoted post-update | Forever |
| `pre-update` | Before update | Until matching post-update + 14 days |
| `post-update` | After update | Until next pre-update + 14 days |
| `mai-checkpoint` | MAI data checkpoint | Follows backup retention |

### Protection Logic

```rust
fn is_protected(&self, snapshot: &SnapshotInfo) -> bool {
    snapshot.tags.iter().any(|tag| {
        self.config.protected_tags.contains(tag)
    })
}
```

## Prune Operation

### What Prune Does

1. Identifies unreferenced pack files
2. Rewrites packs to remove unreferenced blobs
3. Updates index files
4. Removes empty pack files

### Prune Safety Sequence

```bash
# 1. Always verify first
restic check --read-data --repo /mnt/backup

# 2. Preview what would be removed
restic forget --keep-daily 14 --keep-weekly 8 --keep-monthly 12 --prune --dry-run

# 3. Apply retention with prune
restic forget --keep-daily 14 --keep-weekly 8 --keep-monthly 12 --prune

# 4. Verify after prune
restic check --read-data
```

### Prune Safety Checks

- [ ] Repository verified with `restic check --read-data`
- [ ] No concurrent operations
- [ ] Sufficient disk space (2x repository size)
- [ ] Backup of repository config
- [ ] Recent restore test passed

## Retention Exceptions

### Special Cases

| Scenario | Handling |
|----------|----------|
| Pre-update snapshot | Kept until matching post-update exists + 14 days |
| Post-update snapshot | Kept until next pre-update + 14 days |
| Manual snapshots | Never auto-deleted (protected tag) |
| Recovery checkpoints | Never auto-deleted (protected tag) |
| MAI checkpoints | Follows standard retention |
| LastKnownGood | Never auto-deleted (protected tag) |

### Pre/Post Update Logic

```bash
# Before update
restic backup --tag "pre-update" --tag "snapshot-<uuid>" /path/to/data

# After successful update
restic backup --tag "post-update" --tag "snapshot-<uuid>" /path/to/data

# Retention preserves both until pair complete + 14 days
restic forget \
    --keep-tag "pre-update" \
    --keep-tag "post-update" \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune
```

## Retention Verification

### Dry Run

```bash
restic forget \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune \
    --dry-run \
    --repo /mnt/backup
```

### Verification Steps

```bash
# 1. Preview deletions
restic forget --keep-daily 14 --keep-weekly 8 --keep-monthly 12 --dry-run --repo /mnt/backup

# 2. Apply retention
restic forget --keep-daily 14 --keep-weekly 8 --keep-monthly 12 --prune --repo /mnt/backup

# 3. Verify repository integrity
restic check --read-data --repo /mnt/backup

# 4. Verify snapshot count
restic snapshots --repo /mnt/backup | wc -l
```

## Compliance

### Data Protection Regulations

| Regulation | Requirement | Configuration |
|------------|-------------|---------------|
| **GDPR Art. 17** | Right to erasure | Manual snapshot deletion on request |
| **HIPAA** | 6-year minimum | `keep_yearly = 6` |
| **SOX** | 7-year financial | `keep_yearly = 7` |
| **PCI DSS** | 1-year minimum | Default 12 months sufficient |
| **CCPA** | Deletion on request | Manual delete API |

### Audit Trail

```json
{
  "timestamp": "2026-11-24T02:00:00Z",
  "operation": "retention",
  "action": "forget",
  "snapshots_removed": 5,
  "snapshots_kept": 42,
  "bytes_freed": 10737418240,
  "policy": {
    "keep_daily": 14,
    "keep_weekly": 8,
    "keep_monthly": 12
  }
}
```

## Disaster Recovery

### Retention Failure Recovery

```bash
# If prune interrupted
restic rebuild-index --repo /mnt/backup

# If prune corrupted data
restic repair index --repo /mnt/backup
restic repair snapshots --repo /mnt/backup

# Restore from secondary
restic copy --from-repo /mnt/secondary --to-repo /mnt/primary --snapshot latest
```

### Accidental Deletion Recovery

```bash
# If protected snapshot accidentally deleted
# 1. Check secondary repository
restic snapshots --repo /mnt/secondary

# 2. Copy back
restic copy --from-repo /mnt/secondary --to-repo /mnt/primary --snapshot <id>

# 3. Re-tag
restic tag --tag "manual" <snapshot-id> --repo /mnt/primary
```

## Testing Retention

### Unit Tests

- [ ] Retention policy parsing
- [ ] Tag-based protection
- [ ] Dry-run accuracy
- [ ] Prune safety checks

### Integration Tests

- [ ] Daily retention after 14 days
- [ ] Weekly retention after 8 weeks
- [ ] Monthly retention after 12 months
- [ ] Protected snapshot preservation
- [ ] Prune after forget

### Validation Tests

- [ ] Repository integrity after prune
- [ ] Restore from retained snapshots
- [ ] Storage space reclaimed
- [ ] No protected snapshots deleted

## Monitoring

### Metrics

```prometheus
# Snapshots retained by category
restic_snapshots_daily_total
restic_snapshots_weekly_total
restic_snapshots_monthly_total

# Retention operations
restic_forget_duration_seconds
restic_prune_duration_seconds
restic_snapshots_removed_total
restic_bytes_freed_total
```

### Alerts

```yaml
- alert: RetentionNotRunning
  expr: time() - restic_last_forget_timestamp > 86400
  for: 1h
  labels:
    severity: warning

- alert: RetentionRemovedTooMany
  expr: increase(restic_snapshots_removed_total[1h]) > 100
  for: 0m
  labels:
    severity: warning
```

## Compliance Matrix

| Regulation | Requirement | Configuration |
|------------|-------------|---------------|
| GDPR Art. 17 | Right to erasure | Manual delete on request |
| HIPAA | 6-year retention | `keep_yearly = 6` |
| SOX | 7-year financial | `keep_yearly = 7` |
| PCI DSS | 1-year minimum | Default 12 months OK |
| CCPA | Deletion on request | Manual delete API |

## Best Practices

1. **Test retention policy** with `--dry-run` before applying
2. **Verify repository** before and after prune
3. **Tag all snapshots** for granular control
4. **Protect critical snapshots** with tags
5. **Monitor prune duration** - alert if too long
6. **Verify after prune** - `restic check --read-data`
7. **Document exceptions** - Why certain snapshots kept
8. **Test restore** after prune - ensure data intact
9. **Document retention policy** - For auditors
10. **Review annually** - Adjust for compliance changes