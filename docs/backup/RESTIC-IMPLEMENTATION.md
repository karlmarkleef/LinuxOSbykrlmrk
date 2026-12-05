# Restic Implementation Details (Milestone 4.8)

## Overview

This document describes the internal implementation of the Restic backup subsystem in Mark Linux, covering the Rust abstractions, command execution patterns, and integration points.

## Architecture

### Core Components

```
mark-backup/
├── executor.rs          # Backup/restore/verify orchestration
├── repository.rs        # Repository management (init, check, stats, snapshots, forget, prune)
├── retention.rs         # Retention policy planner
├── sources.rs           # Backup source discovery/validation
├── credentials.rs       # Credential providers
├── config.rs            # Configuration management
└── cli.rs               # CLI command definitions
```

### Restic Command Execution

All Restic commands are executed via `async_process::Command` with explicit argument arrays (never shell concatenation):

```rust
let mut cmd = Command::new(&config.tools.restic);
cmd.arg("--repo").arg(repo_url);
cmd.env("RESTIC_PASSWORD", password);
cmd.arg("backup").arg("--tag").arg("daily").arg("/path/to/data");
let output = cmd.output().await?;
```

**Key principles:**
- Never use shell concatenation
- Validate executable paths at startup
- Apply operation timeouts (configurable)
- Capture structured JSON output where available
- Handle interruption gracefully

## Repository Management

### Initialization

```bash
restic init --repo /mnt/backup
```

- Verifies repository doesn't exist
- Creates repository with configured password
- Records repository ID for identity verification

### Verification

```bash
# Quick structural check
restic check --repo /mnt/backup

# Full verification with data read
restic check --read-data --repo /mnt/backup
```

**Verification levels:**
| Level | Command | Frequency |
|-------|---------|-----------|
| Quick | `restic check` | After every backup |
| Full | `restic check --read-data` | Weekly |
| Deep | `restic check --read-data --repair` | Monthly (cautious) |

### Statistics

```bash
restic stats --repo /mnt/backup --mode raw-data
```

Returns:
- Total size (bytes)
- Total file count
- Total blob count

### Snapshots

```bash
restic snapshots --repo /mnt/backup --json
```

Returns array of snapshot objects with:
- `id`: Snapshot ID
- `short_id`: Short ID
- `time`: RFC3339 timestamp
- `paths`: Backed up paths
- `tags`: Applied tags
- `hostname`, `username`, `uid`, `gid`

## Backup Orchestration

### Pre-Backup Steps

1. **Verify repository accessibility**
   - Check repository exists and accepts password
   - Verify repository identity (if configured)

2. **Validate sources**
   - Check each source path exists and is accessible
   - Verify MAI data separation (if MAI data in sources)
   - Generate exclude file

3. **Request MAI checkpoint**
   - Call `mark_snapshot_manager::mai_integration::request_mai_checkpoint()`
   - Tag backup with checkpoint ID

### Backup Execution

```bash
restic backup \
    --tag "mark-backup-daily" \
    --tag "snapshot-<uuid>" \
    --tag "mai-checkpoint-<id>" \
    --compression zstd \
    --exclude-file /etc/mark/backup/excludes.txt \
    / /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai
```

**Tags applied:**
- `mark-backup-<type>`: daily/weekly/monthly/manual
- `snapshot-<id>`: Link to snapshot manager snapshot
- `mai-checkpoint-<id>`: MAI checkpoint correlation

### Post-Backup Verification

```bash
restic check --read-data --repo /mnt/backup
```

### Retention Application

```bash
restic forget \
    --keep-daily 14 \
    --keep-weekly 8 \
    --keep-monthly 12 \
    --keep-tag "manual" \
    --keep-tag "recovery-checkpoint" \
    --keep-tag "last-known-good" \
    --keep-tag "pre-update" \
    --keep-tag "mai-checkpoint" \
    --prune \
    --repo /mnt/backup
```

## Retention Policy

### Default Schedule

| Category | Retention | Description |
|----------|-----------|-------------|
| Daily | 14 | Last 14 daily snapshots |
| Weekly | 8 | Last 8 weekly snapshots (last of week) |
| Monthly | 12 | Last 12 monthly snapshots (last of month) |
| Yearly | 0 | Disabled by default |

### Protected Tags (Never Auto-Deleted)

| Tag | Description |
|-----|-------------|
| `manual` | User-created snapshots |
| `recovery-checkpoint` | Recovery environment checkpoints |
| `last-known-good` | Promoted post-update snapshots |
| `pre-update` | Until matching post-update exists |
| `post-update` | Until next pre-update + 14 days |
| `mai-checkpoint` | MAI data checkpoints |

## Restore Operations

### Planning

```bash
# List available snapshots
restic snapshots --repo /mnt/backup --json

# Show snapshot details
restic snapshots --repo /mnt/backup --json | jq '.[] | select(.id == "<id>")'

# Dry-run restore
restic restore <snapshot-id> --target /tmp/restore-test --dry-run --repo /mnt/backup
```

### Execution

```bash
# Full restore
restic restore latest --target /mnt/restore --repo /mnt/backup

# Partial restore
restic restore <snapshot-id> --target /mnt/restore --include /etc --include /home/user --repo /mnt/backup
```

### Verification

```bash
# Compare restored files with snapshot
restic diff <snapshot-id-1> <snapshot-id-2>

# Verify file integrity
restic check --read-data --subset <path> --repo /mnt/backup
```

## Credential Handling

### Provider Chain (in order)

1. **Environment variables**
   - `RESTIC_PASSWORD` - direct password
   - `RESTIC_PASSWORD_COMMAND` - command to execute

2. **Password command** (configured in `backup.password_command`)
   - Executes command, captures stdout
   - Default: `/usr/lib/mark/backup/get-password.sh`

3. **Keyfile** (recovery)
   - Path: `/etc/mark/backup/keys/<repo-hash>.key`
   - Permissions: 0600 (Unix)

### Security Requirements

- No passwords in source code
- No passwords in config files
- No credentials in logs
- Password command output not logged
- Keyfiles 0600 permissions

## MAI Integration

### Pre-Backup Checkpoint

```rust
let checkpoint = request_mai_checkpoint(snapshot_id).await?;
if let Some(cp) = checkpoint {
    cmd.arg("--tag").arg(format!("mai-checkpoint-{}", cp.checkpoint_id));
}
```

### MAI Data Separation Verification

```rust
fn verify_mai_separation() -> Result<bool, SnapshotError> {
    // Check MAI data LV exists and is separate from root
    // Verify it's a thick LV, not thin
}
```

### MAI Data Paths

- `/var/lib/mark/mai` (mounted from `/dev/mark-vg/lv-mai-data`)
- Tagged with `mai-checkpoint-<id>`
- Follows standard retention policy

## systemd Integration

### Daily Backup Timer

```ini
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

### Service Template

```ini
[Unit]
Description=Daily Restic Backup
After=network-online.target
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/bin/mark-backup backup daily
EnvironmentFile=-/etc/mark/backup.env
StandardOutput=journal
StandardError=journal

# Security
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=strict
ProtectHome=yes
ReadWritePaths=/var/lib/mark/backup /mnt/backup /etc/mark

# Resources
MemoryMax=2G
CPUQuota=50%
```

### Weekly/Monthly Timers

- Weekly: `OnCalendar=weekly`, `RandomizedDelaySec=1h`
- Monthly: `OnCalendar=*-*-01 04:00`, `RandomizedDelaySec=2h`

### Retention Timer

```ini
[Timer]
OnCalendar=weekly
Persistent=true
RandomizedDelaySec=3h
```

### Verification Timer

```ini
[Timer]
OnCalendar=weekly
Persistent=true
RandomizedDelaySec=2h
```

## Configuration Schema

### /etc/mark/backup.toml

```toml
[backup]
repository = "/mnt/backup"
password_command = "/usr/lib/mark/backup/get-password.sh"
compression = "zstd"
exclude_file = "/etc/mark/backup/excludes.txt"
paths = "/ /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai"
tags = []
dry_run = false

[retention]
keep_daily = 14
keep_weekly = 8
keep_monthly = 12
keep_yearly = 0
prune = true
protected_tags = ["manual", "recovery-checkpoint", "last-known-good", "pre-update", "mai-checkpoint"]

[schedule]
daily = "02:00"
weekly = "Sun 03:00"
monthly = "01 04:00"
randomized_delay = "30m"

[verification]
read_data = true
interval_days = 7
repair = false

[alerts]
on_failure = ["journal", "email"]
on_success = ["journal"]
email_recipient = "admin@mark-linux.local"

[credentials]
password_command = "/usr/lib/mark/backup/get-password.sh"
keyring_service = "mark-backup"
use_keyring = true

[repository]
expected_id = ""
verify_identity = true
repo_type = "local"

[tools]
restic = "/usr/bin/restic"
rclone = "/usr/bin/rclone"
crudini = "/usr/bin/crudini"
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
/mnt/backup
```

## Error Handling

### Error Categories

| Error | Action |
|-------|--------|
| Repository not accessible | Alert, retry with backoff |
| Invalid password | Alert immediately, do not retry |
| Repository identity mismatch | Alert critical, manual intervention |
| Backup failed | Alert, do not apply retention |
| Verification failed | Alert, attempt repair |
| Restore failed | Alert critical, manual intervention |

### Retry Logic

- Exponential backoff for transient failures
- Max 3 retries for network operations
- No retry for authentication failures

## Testing Strategy

### Unit Tests (No External Dependencies)

- Config parsing/validation
- Retention policy calculation
- Source exclusion logic
- Credential loading (mocked)
- CLI argument parsing
- Output formatting

### Mocked Integration Tests

- Restic executor with mocked process output
- Repository operations with mocked restic JSON output
- Retention planning with simulated snapshots
- MAI checkpoint coordination (stub provider)

### Real Restic Tests (If Available)

- Init/backup/restore to temp directory
- Verify repository identity
- Retention enforcement
- Restore verification

## Limitations

1. **No actual Restic operations in tests** - Requires Linux/restic binary
2. **No S3/SFTP support** - Only local repositories implemented
3. **Keyring optional** - Requires `keyring` feature flag
4. **MAI provider stubbed** - Returns unavailable
5. **No GUI** - CLI only
6. **No cross-repo deduplication** - Per-repository only

## Future Enhancements

- S3/SFTP repository support
- Keyring integration (libsecret)
- Web UI for backup management
- Incremental forever with synthetic fulls
- Cross-repository deduplication
- Automated key rotation
- Ransomware detection (anomaly detection)
- Webhook notifications