# Restic Backup Architecture (Milestone 4.8)

## Overview

The Restic Backup subsystem provides reliable, encrypted, deduplicated backups for Mark Linux with integration into the snapshot and recovery ecosystem.

## Requirements

### Approved Backup Destinations
- External drive (USB, eSATA, etc.)
- NAS (NFS, SMB, SFTP, S3-compatible)

### Core Features
- Repository initialization and verification
- Backup scheduling (systemd timers)
- Snapshot listing and management
- Restore planning and execution
- Restore verification
- Retention policy enforcement
- Backup status reporting
- Failure reporting and alerting
- Credential handling (secure, no plaintext in logs)
- Backup journaling
- MAI checkpoint coordination

### Retention Policy

| Category | Retention |
|----------|-----------|
| Daily | 14 |
| Weekly | 8 |
| Monthly | 12 |

### Security Requirements
- No repository passwords in source code
- No credentials exposed in logs
- No automatic deletion when repository state uncertain
- No treating successful backup as proof restoration works
- Test restore operations using disposable test data
- Never overwrite user backup repositories during tests
- Verify repository identity before destructive retention operations

## Architecture

### Components

```
┌─────────────────────────────────────────────────────────────┐
│                    Restic Backup Subsystem                   │
├─────────────────────────────────────────────────────────────┤
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐      │
│  │  Scheduler   │  │  Executor    │  │  Verifier    │      │
│  │ (systemd     │  │  (restic     │  │  (restore    │      │
│  │  timers)     │  │   commands)  │  │   verify)    │      │
│  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘      │
│         │                 │                 │              │
│         ▼                 ▼                 ▼              │
│  ┌─────────────────────────────────────────────────────┐   │
│  │              Restic Repository Manager               │   │
│  │  - Repository init/verify                            │   │
│  │  - Credential management (keyring/env)              │   │
│  │  - Retention policy enforcement                     │   │
│  │  - Backup/restore orchestration                     │   │
│  └─────────────────────────────────────────────────────┘   │
│         │                 │                 │              │
│         ▼                 ▼                 ▼              │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐      │
│  │   Local      │  │   NAS/SMB    │  │   S3/Cloud   │      │
│  │   Drive      │  │   (NFS/CIFS) │  │   (S3 API)   │      │
│  └──────────────┘  └──────────────┘  └──────────────┘      │
└─────────────────────────────────────────────────────────────┘
```

### Data Flow

```
Backup Flow:
1. Scheduler triggers backup (daily/weekly/monthly)
2. Executor creates snapshot via Snapshot Manager (4.5)
3. Executor runs: restic backup --tag <snapshot-id> <paths>
4. Verifier runs: restic check --read-data
5. Scheduler applies retention policy
6. Status reported via journal/logs

Restore Flow:
1. User requests restore (via CLI or recovery env)
2. Executor lists snapshots: restic snapshots
3. User selects snapshot
4. Executor runs: restic restore <snapshot-id> --target <path>
5. Verifier runs: restic check --read-data (optional)
6. Status reported
```

## Repository Structure

### Repository Layout
```
<repository>/
├── config                    # Repository config (encrypted)
├── keys/                     # Key files (one per password)
│   └── <key-id>
├── data/                     # Pack files
│   ├── <hash-prefix>/
│   │   └── <pack-id>
├── index/                    # Index files
│   ├── <hash-prefix>/
│   │   └── <index-id>
├── snapshots/                # Snapshot metadata
│   └── <snapshot-id>.json
└── locks/                    # Lock files (exclusive access)
    └── <lock-id>
```

### Backup Paths (Default)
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

## Credential Management

### Storage
- **Primary**: System keyring (libsecret/gnome-keyring)
- **Fallback**: Environment variables (`RESTIC_PASSWORD`, `RESTIC_REPOSITORY`)
- **Recovery**: Encrypted keyfile in `/etc/mark/backup/keys/`

### Key Derivation
- PBKDF2 with 100,000 iterations
- AES-256 encryption
- Unique salt per repository

### Rotation
- Annual password rotation recommended
- `restic key add` / `restic key remove`
- Old keys retained for existing snapshots

## Scheduling

### Systemd Timers

#### Daily Backup (02:00)
```ini
# /etc/systemd/system/mark-backup-daily.timer
[Unit]
Description=Daily Restic Backup
Requires=mark-backup-daily.service

[Timer]
OnCalendar=daily
Persistent=true
RandomizedDelaySec=30m

[Install]
WantedBy=timers.target
```

```ini
# /etc/systemd/system/mark-backup-daily.service
[Unit]
Description=Daily Restic Backup
After=network-online.target
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/lib/mark/backup/backup.sh daily
EnvironmentFile=/etc/mark/backup.env
```

#### Weekly Backup (Sunday 03:00)
```ini
OnCalendar=weekly
Persistent=true
RandomizedDelaySec=1h
```

#### Monthly Backup (1st of month 04:00)
```ini
OnCalendar=*-*-01 04:00
Persistent=true
RandomizedDelaySec=2h
```

### Backup Script
```bash
#!/bin/bash
# /usr/lib/mark/backup/backup.sh

set -euo pipefail

BACKUP_TYPE="${1:-daily}"
CONFIG="/etc/mark/backup.toml"
REPO=$(crudini --get "$CONFIG" backup repository)
PASSWORD_CMD=$(crudini --get "$CONFIG" backup password_command)

export RESTIC_REPOSITORY="$REPO"
export RESTIC_PASSWORD_COMMAND="$PASSWORD_CMD"

# Create snapshot for consistency
SNAPSHOT_ID=$(mark-snapshot-manager create --kind "Backup" --name "backup-$(date +%Y%m%d-%H%M%S)" --json | jq -r .snapshot_id)

# Run backup
restic backup \
    --tag "mark-backup-$BACKUP_TYPE" \
    --tag "snapshot-$SNAPSHOT_ID" \
    --exclude-file /etc/mark/backup/excludes.txt \
    / /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai 2>&1 | logger -t mark-backup

# Verify
restic check --read-data

# Apply retention
restic forget \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune

# Cleanup snapshot
mark-snapshot-manager delete "$SNAPSHOT_ID" || true
```

## Restore Operations

### Restore Planning
```bash
# List available snapshots
restic snapshots --json

# Show snapshot details
restic snapshots --json | jq '.[] | select(.id == "<id>")'

# Dry-run restore
restic restore <snapshot-id> --target /tmp/restore-test --dry-run
```

### Restore Execution
```bash
# Full restore
restic restore latest --target /mnt/restore

# Partial restore
restic restore <snapshot-id> --target /mnt/restore --include /etc --include /home/user

# Verify after restore
restic check --read-data
```

### Restore Verification
```bash
# Compare restored files with snapshot
restic diff <snapshot-id-1> <snapshot-id-2>

# Verify file integrity
restic check --read-data --subset <path>
```

## Retention Policy

### Implementation
```bash
# Applied after each backup
restic forget \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --prune
```

### Rules
- **Daily**: Keep last 14 daily snapshots
- **Weekly**: Keep last 8 weekly snapshots (last of week)
- **Monthly**: Keep last 12 monthly snapshots (last of month)
- **Yearly**: Not configured (optional)
- **Prune**: Remove unreferenced data after forget

### MAI Coordination
- Backup runs after MAI checkpoint completes
- MAI data included in backup paths
- MAI checkpoint ID tagged in backup

## Monitoring & Alerting

### Status Reporting
```json
{
  "timestamp": "2026-11-24T02:00:00Z",
  "type": "backup",
  "type_detail": "daily",
  "status": "success",
  "duration_seconds": 342,
  "repository": "/mnt/backup",
  "snapshot_id": "abc123",
  "files_new": 142,
  "files_changed": 23,
  "bytes_added": 104857600,
  "duration_seconds": 342,
  "retention_applied": true,
  "pruned_bytes": 52428800
}
```

### Failure Reporting
```json
{
  "timestamp": "2026-11-24T02:00:00Z",
  "type": "backup",
  "type_detail": "daily",
  "status": "failed",
  "error": "Repository unavailable: connection timeout",
  "repository": "s3://bucket/backups",
  "retry_count": 3,
  "next_retry": "2026-11-24T04:00:00Z"
}
```

### Alerting
- Systemd service failure → journalctl alert
- Backup failure → systemd status email
- Repository unavailable → persistent retry with exponential backoff

## Security

### Encryption
- AES-256 (restic default)
- PBKDF2 with 100,000 iterations
- Unique salt per repository

### Access Control
- Repository password in system keyring
- No passwords in scripts/configs
- Backup user with minimal permissions

### Verification
- `restic check --read-data` after every backup
- Quarterly full `restic check`
- Annual restore test required

## Testing

### Unit Tests
- Credential loading from keyring/env
- Config parsing
- Retention policy calculation
- Snapshot tagging

### Integration Tests
- Backup to local directory
- Backup to S3-compatible (MinIO)
- Backup to NAS (NFS/SMB)
- Restore verification
- Retention policy enforcement

### Validation Tests
- Disposable test data backup/restore
- Restore verification with checksums
- Retention policy enforcement
- Repository identity verification
- Credential handling (no leakage)

### Disaster Recovery Tests
- Full system restore from backup
- Partial restore (/etc, /home)
- Cross-machine restore
- Encrypted repository restore

## Configuration

### /etc/mark/backup.toml
```toml
[backup]
repository = "/mnt/backup"
password_command = "/usr/lib/mark/backup/get-password.sh"
compression = "zstd"
exclude_file = "/etc/mark/backup/excludes.txt"

[retention]
keep_daily = 14
keep_weekly = 8
keep_monthly = 12
keep_yearly = 0
prune = true

[schedule]
daily = "02:00"
weekly = "Sun 03:00"
monthly = "01 04:00"

[verification]
read_data = true
interval_days = 90

[alerts]
on_failure = ["journal", "email"]
on_success = ["journal"]
email_recipient = "admin@mark-linux.local"

[credentials]
password_command = "/usr/lib/mark/backup/get-password.sh"
keyring_service = "mark-backup"

[repository]
# Local
# path = "/mnt/backup"

# S3
# s3_url = "s3://bucket/backups"
# s3_region = "us-east-1"

# SFTP
# sftp_host = "backup.example.com"
# sftp_user = "backup"
```

### Exclude File
```
/proc
/sys
/dev
/run
/tmp
/var/tmp
/var/cache
/var/lib/docker
/mnt
/media
/lost+found
*.tmp
*.cache
*.log
/var/cache/*
/var/lib/docker/*
```

## Limitations

1. **No built-in scheduling** - Relies on systemd timers
2. **No GUI** - CLI only
3. **No deduplication across repos** - Per-repository dedup
4. **No incremental forever** - Requires periodic full backup
5. **No built-in encryption key rotation** - Manual process

## Future Enhancements

- Web UI for backup management
- Incremental forever with synthetic fulls
- Cross-repository deduplication
- Automated key rotation
- Integration with cloud providers (Azure, GCS)
- Ransomware detection (anomaly detection on backup size)