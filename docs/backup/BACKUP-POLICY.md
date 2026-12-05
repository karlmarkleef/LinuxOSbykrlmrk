# Backup Policy (Milestone 4.8)

## Overview

This document defines the backup policy for Restic backups in Mark Linux, specifying what is backed up, when, and how.

## Backup Sources

### Default Backup Paths

```
/ (root)                      # Excludes: /proc, /sys, /dev, /run, /tmp, /var/tmp
/boot                         # Boot partition
/var/lib/mark/snapshots       # Snapshot metadata
/var/lib/mark/mai             # MAI data (if separate)
/etc                          # System config
/home                         # User data
/var/log                      # Logs (optional)
```

### Excludes

```
/proc, /sys, /dev, /run
/tmp, /var/tmp
/var/cache, /var/lib/docker
/mnt, /media
/lost+found
*.tmp, *.cache, *.log (configurable)
```

### Special Handling

| Path | Treatment |
|------|-----------|
| `/` | Root filesystem, excludes virtual FS |
| `/boot` | Separate partition, always backed up |
| `/var/lib/mark/snapshots` | Snapshot metadata, critical for recovery |
| `/var/lib/mark/mai` | MAI data, requires checkpoint |
| `/etc` | System configuration |
| `/home` | User data |
| `/var/log` | System logs |

## Backup Schedule

### Default Schedule

| Frequency | Time | Timer | Randomized Delay |
|-----------|------|-------|------------------|
| Daily | 02:00 | mark-backup-daily.timer | 30m |
| Weekly | Sun 03:00 | mark-backup-weekly.timer | 1h |
| Monthly | 1st 04:00 | mark-backup-monthly.timer | 2h |

### Backup Types

| Type | Trigger | Tags | Retention |
|------|---------|------|-----------|
| Daily | Timer (02:00) | `mark-backup-daily`, `daily` | 14 days |
| Weekly | Timer (Sun 03:00) | `mark-backup-weekly`, `weekly` | 8 weeks |
| Monthly | Timer (1st 04:00) | `mark-backup-monthly`, `monthly` | 12 months |
| Manual | User request | `mark-backup-manual`, `manual` | Never auto-delete |
| Pre-update | Before update | `pre-update` | Until post-update + 14d |
| Post-update | After update | `post-update` | Until next pre-update + 14d |
| MAI checkpoint | MAI request | `mai-checkpoint` | Follows backup retention |

## Retention Policy

### Default Retention Schedule

| Category | Retention | Description |
|----------|-----------|-------------|
| **Daily** | 14 days | Keep last 14 daily snapshots |
| **Weekly** | 8 weeks | Keep last 8 weekly snapshots (last of week) |
| **Monthly** | 12 months | Keep last 12 monthly snapshots (last of month) |
| **Yearly** | 0 years | Disabled by default |

### Rationale

| Category | Rationale |
|----------|-----------|
| Daily (14) | Covers 2 weeks of daily changes; sufficient for recent file recovery |
| Weekly (8) | Covers 2 months of weekly milestones; balances granularity and storage |
| Monthly (12) | Covers 1 year of monthly milestones; compliance/regulatory |
| Yearly (0) | Disabled by default; enable for long-term archival |

### Special Retention Rules

| Scenario | Policy |
|----------|--------|
| Pre-update snapshots | Kept until post-update created + 14 days |
| Post-update snapshots | Kept until next pre-update + 14 days |
| Manual snapshots | Never auto-deleted (protected) |
| Recovery checkpoints | Never auto-deleted (protected) |
| MAI checkpoints | Follows backup retention |
| LastKnownGood | Never auto-deleted (protected) |

## Implementation

### restic forget Command

```bash
restic forget \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --keep-yearly 0 \
    --prune \
    --repo /mnt/backup
```

### Tag-Based Retention

```bash
# Keep all pre-update snapshots until post-update exists
restic forget \
    --keep-tag "pre-update" \
    --keep-tag "post-update" \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune
```

### MAI Coordination

```bash
# MAI checkpoints tagged separately
restic backup --tag "mai-checkpoint-<id>" /var/lib/mark/mai

# MAI checkpoints follow backup retention
restic forget \
    --keep-tag "mai-checkpoint" \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12
```

## Prune Operation

### What Prune Does

1. Identifies unreferenced pack files
2. Rewrites packs to remove unreferenced blobs
3. Updates index files
4. Removes empty pack files

### Prune Safety

```bash
# Always run check before prune
restic check --read-data --repo /mnt/backup

# Then prune
restic forget --keep-daily 14 --keep-weekly 8 --keep-monthly 12 --prune --repo /mnt/backup
```

### Prune Safety Checks

- [ ] Repository verified with `restic check --read-data`
- [ ] No concurrent operations
- [ ] Sufficient disk space (2x repository size)
- [ ] Backup of repository config
- [ ] Recent restore test passed

## Retention Exceptions

### Protected Snapshots (Never Auto-Deleted)

| Tag | Description |
|-----|-------------|
| `manual` | User-created snapshots |
| `recovery-checkpoint` | Recovery environment checkpoints |
| `last-known-good` | Promoted post-update snapshots |
| `pre-update` | Until matching post-update exists |
| `mai-checkpoint` | MAI data checkpoints |

### Implementation

```bash
# Protect tagged snapshots
restic forget \
    --keep-tag "manual" \
    --keep-tag "recovery-checkpoint" \
    --keep-tag "last-known-good" \
    --keep-tag "pre-update" \
    --keep-tag "mai-checkpoint" \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune
```

## Snapshot Tagging Strategy

### Standard Tags

| Tag | Applied To | Retention |
|-----|------------|-----------|
| `daily` | Daily scheduled backups | 14 days |
| `weekly` | Weekly scheduled backups | 8 weeks |
| `monthly` | Monthly scheduled backups | 12 months |
| `pre-update` | Pre-update snapshots | Until post-update + 14 days |
| `post-update` | Post-update snapshots | Until next pre-update + 14 days |
| `manual` | User-initiated | Never auto-delete |
| `recovery-checkpoint` | Recovery env checkpoints | Never auto-delete |
| `last-known-good` | Promoted post-update | Never auto-delete |
| `mai-checkpoint` | MAI data checkpoints | Follows backup retention |

### Tagging in Backup Script

```bash
restic backup \
    --tag "daily" \
    --tag "snapshot-$SNAPSHOT_ID" \
    --tag "backup-type-daily" \
    /path/to/data
```

## Retention Verification

### Dry Run

```bash
# Preview what would be deleted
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

### Data Protection

- **GDPR**: Right to erasure - manual snapshot deletion on request
- **HIPAA**: 6-year minimum for healthcare - adjust `keep_yearly`
- **SOX**: 7-year financial records - adjust `keep_yearly`
- **PCI DSS**: 1-year minimum - default 12 months sufficient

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