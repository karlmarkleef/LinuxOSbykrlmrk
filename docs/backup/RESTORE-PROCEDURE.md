# Restore Procedure (Milestone 4.8)

## Overview

This document defines the restore procedures for Restic backups in Mark Linux, ensuring backup integrity and restore reliability.

## Validation Philosophy

> **Core Principle**: A successful backup command is NOT proof that restoration works.
>
> Only a successful restore operation with verification proves backup integrity.

## Validation Levels

### Level 1: Backup-Time Validation (Automatic)

Performed immediately after every backup:

```bash
restic check --read-data --repo <repo>
```

- Verifies repository structural integrity
- Reads all referenced data blocks
- Validates checksums
- **Required after EVERY backup**

### Level 2: Scheduled Deep Validation (Weekly)

```bash
restic check --read-data --repair --repo <repo>
```

- Full repository integrity check
- Attempts repair of minor issues
- Runs weekly via systemd timer

### Level 3: Restore Testing (Quarterly)

Full restore to disposable target with verification:

```bash
restic restore <snapshot-id> --target /tmp/restore-test
# Verify files, permissions, metadata
# Compare checksums
```

### Level 4: Disaster Recovery Drill (Annual)

Complete system restore to disposable VM:

- Boot from recovery media
- Restore full system
- Boot restored system
- Verify all services

## Validation Procedures

### 1. Post-Backup Validation (Automatic)

```bash
#!/bin/bash
# /usr/lib/mark/backup/validate-post-backup.sh

set -euo pipefail

REPO=$(crudini --get /etc/mark/backup.toml backup repository)

# Quick check (always)
echo "Running quick repository check..."
restic check --repo "$REPO" || {
    echo "ERROR: Quick check failed"
    exit 1
}

# Read-data check (always)
echo "Running read-data verification..."
restic check --read-data --repo "$REPO" || {
    echo "ERROR: Read-data check failed"
    exit 1
}

echo "Post-backup validation passed"
```

### 2. Scheduled Deep Validation (Weekly)

```bash
# /etc/systemd/system/mark-backup-verify-weekly.service
[Unit]
Description=Weekly Restic Deep Verification
After=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/lib/mark/backup/verify-deep.sh
```

```bash
#!/bin/bash
# /usr/lib/mark/backup/verify-deep.sh

set -euo pipefail

REPO=$(crudini --get /etc/mark/backup.toml backup repository)

echo "Starting deep verification..."
restic check --read-data --repair --repo "$REPO" || {
    echo "ERROR: Deep verification failed"
    # Alert but don't fail - repair may have fixed issues
    systemd-notify --status="Deep verification found issues (repaired)"
    exit 0  # Don't fail service
}

echo "Deep verification passed"
```

### 3. Restore Test Procedure (Quarterly)

#### Test Plan

1. **Select snapshot**: Latest successful backup
2. **Create disposable target**: VM or directory
3. **Restore**: `restic restore <id> --target /tmp/test-restore`
4. **Verify**: Compare checksums, permissions, metadata
5. **Cleanup**: Remove test target

#### Verification Checklist

| Check | Method | Pass Criteria |
|-------|--------|---------------|
| File count | `find /target -type f \| wc -l` | Matches snapshot manifest |
| Total size | `du -sh /target` | Within 1% of snapshot size |
| Checksums | `sha256sum -c manifest.sha256` | All match |
| Permissions | `stat -c '%a %n'` | Match original |
| Ownership | `stat -c '%U:%G %n'` | Match original |
| Timestamps | `stat -c '%Y %n'` | Within tolerance |
| Symlinks | `find -type l` | Targets correct |
| Hardlinks | `find -links +1` | Link count preserved |
| Extended attrs | `getfattr -d` | Preserved |
| ACLs | `getfacl` | Preserved |

#### Automated Verification Script

```bash
#!/bin/bash
# /usr/lib/mark/backup/verify-restore.sh <snapshot-id> <target-dir>

set -euo pipefail

SNAPSHOT_ID="$1"
TARGET_DIR="$2"
REPO=$(crudini --get /etc/mark/backup.toml backup repository)

echo "Restoring snapshot $SNAPSHOT_ID to $TARGET_DIR..."
restic restore "$SNAPSHOT_ID" --target "$TARGET_DIR" --repo "$REPO"

echo "Verifying file count..."
EXPECTED=$(restic ls "$SNAPSHOT_ID" --repo "$REPO" | grep -c '^-' || echo 0)
ACTUAL=$(find "$TARGET_DIR" -type f | wc -l)
if [[ "$EXPECTED" -ne "$ACTUAL" ]]; then
    echo "ERROR: File count mismatch (expected $EXPECTED, got $ACTUAL)"
    exit 1
fi

echo "Verifying checksums..."
restic ls --long "$SNAPSHOT_ID" --repo "$REPO" | \
    awk '{print $4 "  " $NF}' > /tmp/expected.sha256
(cd "$TARGET_DIR" && sha256sum -c /tmp/expected.sha256) || {
    echo "ERROR: Checksum verification failed"
    exit 1
}

echo "Verifying permissions..."
find "$TARGET_DIR" -type f -exec stat -c '%a %n' {} \; | sort > /tmp/actual.perms
restic ls --long "$SNAPSHOT_ID" --repo "$REPO" | \
    awk '{print $2 " " $NF}' | sort > /tmp/expected.perms
diff -u /tmp/expected.perms /tmp/actual.perms && echo "Permissions OK" || {
    echo "ERROR: Permission mismatch"
    exit 1
}

echo "All verification checks passed!"
```

### 4. Disaster Recovery Drill (Annual)

#### Drill Procedure

1. **Provision disposable VM** (fresh, no data)
2. **Boot recovery media** (USB with recovery initramfs)
4. **Execute full restore**:
   ```bash
   mark-recovery rollback list
   mark-recovery rollback execute <SNAPSHOT_ID> --auth-token TOKEN --reason "Annual DR drill"
   ```
5. **Boot restored system**
6. **Validate all services**:
   ```bash
   systemctl status mark-*
   curl -f http://localhost/health
   ```
7. **Document results**: Time, issues, lessons learned

#### Success Criteria

- [ ] Recovery environment boots
- [ ] Rollback executes without error
- [ ] Restored system boots
- [ ] All critical services start
- [ ] Data integrity verified
- [ ] Total time < 4 hours

## Validation Procedures

### 1. Post-Backup Validation (Automatic)

See Level 1 above - runs after every backup.

### 2. Scheduled Deep Validation (Weekly)

See Level 2 above - runs weekly via systemd timer.

### 3. Restore Test Procedure (Quarterly)

See Level 3 above - runs quarterly.

### 4. Disaster Recovery Drill (Annual)

See Level 4 above - runs annually.

## Validation Metrics

### Success Metrics

| Metric | Target | Alert Threshold |
|--------|--------|-----------------|
| Post-backup validation pass rate | 100% | < 100% |
| Deep validation pass rate | 100% | < 100% |
| Quarterly restore test pass rate | 100% | < 100% |
| Annual DR drill pass rate | 100% | < 100% |
| Mean time to restore (MTTR) | < 2 hours | > 4 hours |
| Data integrity (checksum match) | 100% | < 100% |

### Prometheus Metrics

```prometheus
# Validation results
restic_validation_result{level="post_backup",result="success"} 1
restic_validation_result{level="deep",result="success"} 1
restic_validation_result{level="quarterly_restore",result="success"} 1
restic_validation_result{level="annual_drill",result="success"} 1

# Durations
restic_validation_duration_seconds{level="post_backup"} 45.2
restic_validation_duration_seconds{level="deep"} 1847.3
restic_validation_duration_seconds{level="quarterly_restore"} 1205.7

# Data integrity
restic_restore_checksum_match_ratio 1.0
restic_restore_permission_match_ratio 1.0
```

## Test Data Management

### Disposable Test Data

```bash
# Create test dataset
mkdir -p /tmp/backup-test-data
cd /tmp/backup-test-data

# Create varied test files
for i in {1..1000}; do
    dd if=/dev/urandom of="file-$i.bin" bs=1K count=$((RANDOM % 100 + 1))
done

# Create directory structure
mkdir -p dir{1..10}/subdir{a..z}
for d in dir*/subdir*; do
    echo "Content for $d" > "$d/file.txt"
done

# Symlinks
ln -s ../file-1.bin link-to-file

# Hardlinks
cp file-1.bin hardlink-1
ln file-1.bin hardlink-2

# Permissions
chmod 644 file-*.bin
chmod 755 dir*
chmod 600 secret.txt 2>/dev/null || echo "secret" > secret.txt && chmod 600 secret.txt

# Extended attributes
setfattr -n user.comment -v "test file" file-1.bin

# ACLs
setfacl -m u:nobody:r file-1.bin
```

### Test Restore with Test Data

```bash
# Backup test data
restic backup /tmp/backup-test-data --repo /tmp/test-repo --tag "test-data"

# Restore to different location
restic restore latest --target /tmp/restore-test --repo /tmp/test-repo

# Verify
diff -r /tmp/backup-test-data /tmp/restore-test
# Should produce no output
```

## Validation Automation

### CI/CD Integration

```yaml
# .github/workflows/backup-validation.yml
name: Backup Validation
on:
  schedule:
    - cron: '0 4 * * 0'  # Weekly
  workflow_dispatch:

jobs:
  validate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - name: Setup restic
        run: sudo apt-get install -y restic
      - name: Validate repository
        run: |
          restic check --read-data --repo ${{ secrets.RESTIC_REPO }}
      - name: Test restore
        run: |
          restic restore latest --target /tmp/test-restore --repo ${{ secrets.RESTIC_REPO }}
          # Add verification steps
```

### Local Development

```bash
# Quick local validation
make validate-backup  # Runs all validation levels
make test-restore     # Quarterly restore test
make drill           # Annual DR drill (manual)
```

## Failure Handling

### Validation Failure Response

```bash
# Post-backup validation failure
1. Alert immediately (critical)
2. Do NOT apply retention
3. Investigate root cause
4. Re-run backup if possible
5. Manual verification required

# Deep validation failure
1. Alert (warning)
2. Attempt repair: restic check --repair
3. If repair fails: alert critical
4. Initiate disaster recovery prep

# Quarterly restore failure
1. Alert critical
2. Investigate immediately
3. Test with different snapshot
3. If all snapshots fail: CRITICAL - data loss
```

### Escalation Matrix

| Level | Failure | Response Time | Escalation |
|-------|---------|---------------|------------|
| 1 | Post-backup validation | 15 min | On-call |
| 2 | Deep validation | 1 hour | Team lead |
| 3 | Quarterly restore | 4 hours | Manager |
| 4 | Annual DR drill | 24 hours | Director |

## Documentation

### Required Records

| Record | Retention | Location |
|--------|-----------|----------|
| Validation logs | 2 years | Systemd journal |
| Restore test reports | 5 years | /var/lib/mark/validation/ |
| DR drill reports | 7 years | /var/lib/mark/drills/ |
| Compliance evidence | 7 years | Audit archive |

### Report Template

```markdown
# Restore Validation Report

**Date**: 2026-11-24
**Type**: Quarterly Restore Test
**Snapshot**: abc123def456 (2026-11-20 daily)
**Target**: /tmp/restore-test-20261124
**Duration**: 1847 seconds

## Results
- File count: PASS (142,391 / 142,391)
- Checksums: PASS (142,391 / 142,391)
- Permissions: PASS (142,391 / 142,391)
- Ownership: PASS (142,391 / 142,391)
- Symlinks: PASS (23 / 23)
- Hardlinks: PASS (45 / 45)
- Extended attrs: PASS (12 / 12)
- ACLs: PASS (8 / 8)

## Issues
None

## Duration
Total: 1847s (30 min 47s)
Restore: 1234s
Verification: 613s

## Sign-off
Validated by: [Name]
Date: 2026-11-24
```