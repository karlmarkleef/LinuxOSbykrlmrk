# Restic Repository Management (Milestone 4.8)

## Overview

This document describes the repository management for Restic backups in Mark Linux, including initialization, verification, and maintenance.

## Repository Initialization

### Local Repository
```bash
# Initialize local repository
restic init --repo /mnt/backup

# With custom password
RESTIC_PASSWORD="secure-password" restic init --repo /mnt/backup
```

### S3-Compatible Repository
```bash
# S3 (AWS, MinIO, Wasabi, etc.)
restic init --repo s3:s3.amazonaws.com/bucket/backups \
    --option s3.region=us-east-1

# With credentials
export AWS_ACCESS_KEY_ID=...
export AWS_SECRET_ACCESS_KEY=...
restic init --repo s3:bucket/backups
```

### SFTP Repository
```bash
restic init --repo sftp:user@host:/path/to/repo
```

### Repository Configuration

#### config file
```json
{
  "version": 1,
  "id": "repository-uuid",
  "chunker_polynomial": "0x3da3358b4dc173f2b7d4f5a4b8c7d6e1"
}
```

#### Key file (per password)
```
key/<key-id>:
{
  "username": "mark-backup",
  "hostname": "mark-linux",
  "created": "2026-11-24T02:00:00Z",
  "kdf": "PBKDF2",
  "N": 65536,
  "salt": "base64-salt",
  "key": "base64-encrypted-key"
}
```

## Repository Verification

### Basic Verification
```bash
# Quick structural check
restic check --repo /mnt/backup

# Full verification with data read
restic check --read-data --repo /mnt/backup

# Verify specific snapshot
restic check --read-data --snapshot <id> --repo /mnt/backup
```

### Verification Levels

| Level | Command | Duration | Use Case |
|-------|---------|----------|----------|
| Quick | `restic check` | Seconds | Daily |
| Full | `restic check --read-data` | Minutes-Hours | Weekly |
| Subset | `restic check --read-data --subset /path` | Minutes | Targeted |

### Automated Verification
```bash
# Weekly full verification (systemd timer)
restic check --read-data --repo /mnt/backup

# Monthly deep verification
restic check --read-data --repair --repo /mnt/backup  # Use with caution!
```

## Repository Maintenance

### Pruning
```bash
# Apply retention and prune
restic forget \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune \
    --repo /mnt/backup
```

### Repair
```bash
# Repair index (non-destructive)
restic rebuild-index --repo /mnt/backup

# Repair with data recovery (use carefully!)
restic repair index --repo /mnt/backup
restic repair snapshots --repo /mnt/backup
```

### Statistics
```bash
# Repository stats
restic stats --repo /mnt/backup

# Raw stats
restic stats --mode raw-data --repo /mnt/backup

# Per-snapshot stats
restic stats --snapshot latest --repo /mnt/backup
```

## Repository Identity

### Verification Before Operations
```bash
# Verify repository identity before destructive ops
REPO_ID=$(restic cat config --repo /mnt/backup | jq -r .id)
if [[ "$REPO_ID" != "expected-uuid" ]]; then
    echo "Repository identity mismatch!"
    exit 1
fi
```

### Identity in Config
```toml
# /etc/mark/backup.toml
[repository]
expected_id = "repository-uuid"
verify_identity = true
```

## Multi-Repository Strategy

### Primary Repository
- Local external drive
- Daily backups
- Fast restore

### Secondary Repository
- NAS/SMB/NFS
- Weekly backups
- Offsite copy

### Tertiary Repository (Optional)
- Cloud (S3, Azure, GCS)
- Monthly backups
- Geographic redundancy

### Sync Strategy
```bash
# Sync primary to secondary
restic copy --from-repo /mnt/primary --to-repo /mnt/secondary \
    --snapshot latest

# Or use rclone for repository sync
rclone sync /mnt/primary/ /mnt/secondary/ --progress
```

## Repository Migration

### Migration Steps
```bash
# 1. Initialize new repository
restic init --repo /mnt/new-backup

# 2. Copy snapshots
restic copy --from-repo /mnt/old --to-repo /mnt/new --snapshot latest

# 3. Verify
restic check --read-data --repo /mnt/new-backup

# 4. Update config
# Update /etc/mark/backup.toml with new repository path

# 5. Test restore
restic restore latest --target /tmp/test --repo /mnt/new-backup
```

## Disaster Recovery

### Lost Repository Config
```bash
# If config lost but data intact
restic init --repo /mnt/backup  # Recreates config (data preserved)

# Recover key from backup
restic key list --repo /mnt/backup
# If keys lost, data is unrecoverable!
```

### Corrupted Repository
```bash
# 1. Try rebuild-index
restic rebuild-index --repo /mnt/backup

# 2. Try repair
restic repair index --repo /mnt/backup

# 2. Restore from secondary
restic copy --from-repo /mnt/secondary --to-repo /mnt/primary --snapshot latest
```

### Lost Password
```bash
# If password lost but keyfile exists
restic key list --repo /mnt/backup --password-file /etc/mark/backup/keys/keyfile

# If all keys lost: DATA IS UNRECOVERABLE
# Prevention: Store password in multiple secure locations
```

## Monitoring

### Key Metrics
- Repository size (total, unique, compressed)
- Snapshot count
- Last backup timestamp
- Last verification timestamp
- Prune efficiency (bytes removed / bytes processed)

### Alerting Rules
```yaml
# Prometheus alerts
- alert: BackupRepositoryUnavailable
  expr: up{job="restic-backup"} == 0
  for: 5m
  labels:
    severity: critical
  annotations:
    summary: "Restic backup repository unavailable"

- alert: BackupFailed
  expr: restic_backup_status == 1
  for: 0m
  labels:
    severity: critical

- alert: VerificationFailed
  expr: restic_check_status == 1
  for: 0m
  labels:
    severity: warning

- alert: RepositorySizeGrowing
  expr: rate(restic_repo_size_bytes[1d]) > 1000000000
  for: 1h
  labels:
    severity: info
```

## Best Practices

1. **Always verify identity** before destructive operations
2. **Test restores regularly** - at least quarterly
3. **Monitor repository size** - detect unexpected growth
4. **Rotate passwords annually** - use `restic key add/remove`
5. **Keep multiple repositories** - geographic redundancy
6. **Document recovery procedures** - test quarterly
6. **Verify after every backup** - `restic check --read-data`
7. **Prune after forget** - `--prune` flag required
8. **Never skip verification** - especially before prune
9. **Backup the repository config** - store separately
10. **Test disaster recovery annually** - full restore test

## Troubleshooting

### Common Issues

| Issue | Cause | Solution |
|-------|-------|----------|
| Lock timeout | Concurrent access | Wait or `restic unlock` |
| Repository not found | Wrong path/credentials | Verify path/credentials |
| Checksum mismatch | Data corruption | `restic rebuild-index` |
| Lock timeout | Stale lock | `restic unlock` |
| Password wrong | Wrong password/keyfile | Verify password/keyfile |

### Lock Management
```bash
# List locks
restic lock list --repo /mnt/backup

# Remove stale lock
restic unlock --repo /mnt/backup

# Force unlock (careful!)
restic unlock --repo /mnt/backup --remove-all
```

## Best Practices Summary

1. **Initialize with strong password** - 20+ chars, stored in keyring
2. **Verify after every backup** - `restic check --read-data`
3. **Apply retention with prune** - `--prune` required
4. **Test restores quarterly** - Full and partial
5. **Monitor repository health** - Size, errors, last check
6. **Rotate keys annually** - `restic key add` / `restic key remove`
7. **Keep 3 repositories** - Local, NAS, Cloud
8. **Document recovery** - Test quarterly
9. **Never skip verification** - Especially before prune
10. **Document everything** - Recovery depends on it