# Recovery Environment (Milestone 4.7)

## Overview

The Recovery Environment is the userspace runtime that executes within the Recovery LV (lv-recovery). It provides the tools and interfaces needed for system recovery, rollback execution, and diagnostics.

## Environment Specification

### Base System
- **Kernel**: Same as main system (shared /boot)
- **Initramfs**: Minimal recovery initramfs with LVM, ext4, restic modules
- **Root FS**: lv-recovery (ext4, thick LV, 8 GiB default)
- **Init**: systemd (minimal unit set)

### Filesystem Structure

```
/ (lv-recovery)
├── bin/                    # Essential binaries
│   ├── bash                # Shell
│   ├── ls, cp, mv, rm      # Coreutils (static)
│   ├── mount, umount       # Util-linux (static)
│   └── findmnt             # Findmnt (static)
├── sbin/                   # System binaries
│   ├── lvm, lvconvert, lvchange, lvs, vgs, pvscan
│   ├── fsck.ext4, resize2fs, dumpe2fs, tune2fs
│   ├── restic
│   ├── mark-recovery       # Main recovery CLI
│   └── dmeventd
├── lib/                    # Shared libraries
│   ├── libc.so.6
│   ├── libdevmapper.so
│   ├── libuuid.so
│   └── libblkid.so
├── etc/
│   ├── lvm/lvm.conf        # LVM config (recovery-optimized)
│   ├── fstab               # Recovery mount points
│   ├── hostname            # "mark-recovery"
│   ├── resolv.conf         # Minimal DNS (localhost)
│   ├── passwd/group        # Minimal root user
│   └── systemd/            # systemd unit overrides
├── usr/
│   ├── lib/                # Additional libraries
│   └── share/              # Man pages, docs
├── var/
│   ├── lib/mark/           # Mark state
│   │   ├── recovery/       # Recovery state
│   │   │   ├── operations/ # Rollback operations
│   │   │   ├── journal/    # Operation journal
│   │   │   └── exports/    # Exported metadata
│   │   └── snapshots/      # Symlink to /var/lib/mark/snapshots (bind mount)
│   ├── log/mark/           # Mark logs
│   │   └── recovery/       # Recovery logs
│   └── cache/
├── root/                   # Root home
└── tmp/
```

### Systemd Unit Configuration

```ini
# /etc/systemd/system.conf.d/recovery.conf
[Manager]
DefaultTarget=multi-user.target
DefaultTimeoutStartSec=30s
DefaultTimeoutStopSec=10s

# Minimal unit set - no graphical, no network by default
[Install]
WantedBy=multi-user.target
```

### Required Units
```
systemd-udevd.service          # Device management
systemd-journald.service       # Logging
systemd-tmpfiles-setup.service # /tmp setup
systemd-remount-fs.service     # Remount root RW
mark-recovery-setup.service    # Recovery-specific setup
```

### mark-recovery-setup.service
```ini
[Unit]
Description=Mark Recovery Environment Setup
After=systemd-remount-fs.service
Before=multi-user.target

[Service]
Type=oneshot
ExecStart=/usr/lib/mark/recovery/setup.sh
RemainAfterExit=yes

[Install]
WantedBy=multi-user.target
```

## mark-recovery CLI

### Main Command
```bash
mark-recovery [GLOBAL_OPTIONS] <COMMAND> [ARGS]
```

### Global Options
```
--json              Output JSON for automation
--verbose           Verbose logging
--dry-run           Simulate without executing
--config FILE       Custom config file
```

### Commands

#### Rollback Operations
```bash
# List rollback candidates
mark-recovery rollback list [--json]

# Show candidate details
mark-recovery rollback show <SNAPSHOT_ID> [--json]

# Execute rollback (requires authorization token)
mark-recovery rollback execute <SNAPSHOT_ID> --auth-token TOKEN --reason "Reason"

# Check rollback status
mark-recovery rollback status <OPERATION_ID> [--json]

# Cancel pending rollback
mark-recovery rollback cancel <OPERATION_ID>

# Recover interrupted rollback
mark-recovery rollback recover <OPERATION_ID>
```

#### Snapshot Inventory
```bash
# List all snapshots
mark-recovery snapshot list [--kind KIND] [--state STATE] [--health HEALTH] [--json]

# Show snapshot details
mark-recovery snapshot show <SNAPSHOT_ID> [--json]

# Show LastKnownGood
mark-recovery snapshot last-known-good [--json]

# Show rollback candidates
mark-recovery snapshot candidates [--json]
```

#### Diagnostics
```bash
# Collect full diagnostics
mark-recovery diagnose [--output FILE] [--json]

# Export recovery metadata for operation
mark-recovery export <OPERATION_ID> [--output FILE]

# Verify snapshot integrity
mark-recovery verify <SNAPSHOT_ID> [--json]

# Check thin pool health
mark-recovery pool status [--json]

# Check VG status
mark-recovery vg status [--json]
```

#### Backup Operations
```bash
# List restic snapshots
mark-recovery backup list [--repo REPO] [--json]

# Restore from backup
mark-recovery backup restore <SNAPSHOT_ID> --target PATH [--json]

# Verify backup integrity
mark-recovery backup verify [--repo REPO] [--json]
```

#### System
```bash
# Show recovery environment info
mark-recovery info [--json]

# Check tool versions
mark-recovery version

# Self-test
mark-recovery selftest [--json]
```

## mark-recovery Implementation

### Binary Structure
```
mark-recovery
├── main.rs                    # CLI entry point
├── commands/
│   ├── rollback.rs            # Rollback subcommands
│   ├── snapshot.rs            # Snapshot inventory
│   ├── diagnose.rs            # Diagnostics
│   ├── backup.rs              # Backup/restore
│   └── system.rs              # System info
├── output.rs                  # JSON/human formatting
├── config.rs                  # Config loading
└── error.rs                   # Error types
```

### Library Integration
```rust
// Uses libraries from workspace
use mark_snapshot_manager::{list_snapshots, get_snapshot_metadata, ...};
use mark_rollback_orchestrator::{execute_rollback, get_rollback_status, ...};
use mark_storage_backend::{run_command, verify_authorization, ...};
use mark_thin_pool_monitor::{collect_status, ...};
```

### Configuration File
```toml
# /etc/mark/recovery.toml
[recovery]
vg_name = "mark-vg"
thin_pool = "mark-pool"
origin_lv = "lv-root"
recovery_lv = "lv-recovery"

[tools]
lvm = "/sbin/lvm"
fsck = "/sbin/fsck.ext4"
restic = "/usr/bin/restic"

[rollback]
timeout_seconds = 300
poll_interval_seconds = 5
max_retries = 3

[diagnostics]
output_dir = "/var/lib/mark/recovery/exports"
include_logs = true
include_journal = true

[backup]
default_repo = "/mnt/backup"
```

## Recovery Scripts

### rollback.sh
```bash
#!/bin/bash
# /usr/lib/mark/recovery/rollback.sh
# Wrapper for mark-recovery rollback execute

set -euo pipefail

usage() {
    cat <<EOF
Usage: $0 <SNAPSHOT_ID> <AUTH_TOKEN> <REASON>
Execute rollback to specified snapshot.
EOF
}

main() {
    if [[ $# -ne 3 ]]; then
        usage
        exit 1
    fi

    local snapshot_id="$1"
    local auth_token="$2"
    local reason="$3"

    mark-recovery rollback execute "$snapshot_id" \
        --auth-token "$auth_token" \
        --reason "$reason" \
        --json
}

main "$@"
```

### diagnose.sh
```bash
#!/bin/bash
# /usr/lib/mark/recovery/diagnose.sh
# Collect comprehensive diagnostics

set -euo pipefail

OUTPUT_DIR="/var/lib/mark/recovery/exports"
TIMESTAMP=$(date +%Y%m%d-%H%M%S)
OUTPUT_FILE="${OUTPUT_DIR}/diagnostics-${TIMESTAMP}.json"

mkdir -p "${OUTPUT_DIR}"

collect() {
    local cmd="$1"
    local name="$2"
    echo "Collecting ${name}..."
    eval "${cmd}" > "${OUTPUT_DIR}/${name}.txt" 2>&1 || true
}

# System info
collect "uname -a" "uname"
collect "cat /etc/os-release" "os-release"
collect "lscpu" "lscpu"
collect "free -h" "memory"
collect "df -h" "disk-usage"

# LVM info
collect "vgs -v" "vgs"
collect "lvs -a -o +devices" "lvs"
collect "pvs -v" "pvs"
collect "dmsetup ls --tree" "dmsetup"

# Thin pool
collect "lvs -o pool_lv,vg_name,data_percent,metadata_percent,health" "thin-pool"

# Snapshots
mark-recovery snapshot list --json > "${OUTPUT_DIR}/snapshots.json" 2>/dev/null || true

# Rollback operations
mark-recovery rollback list --json > "${OUTPUT_DIR}/rollback-ops.json" 2>/dev/null || true

# Thin pool monitor
mark-recovery pool status --json > "${OUTPUT_DIR}/pool-status.json" 2>/dev/null || true

# VG status
mark-recovery vg status --json > "${OUTPUT_DIR}/vg-status.json" 2>/dev/null || true

# Logs
cp -r /var/log/mark "${OUTPUT_DIR}/logs" 2>/dev/null || true

# Journal
mark-recovery journal --json > "${OUTPUT_DIR}/journal.json" 2>/dev/null || true

# Create final JSON bundle
jq -s '.' "${OUTPUT_DIR}"/*.json > "${OUTPUT_FILE}" 2>/dev/null || true

echo "Diagnostics saved to ${OUTPUT_FILE}"
```

## Integration with Rollback Orchestrator (4.6)

The recovery environment uses the Rollback Orchestrator library directly:

```rust
// In mark-recovery rollback execute command
use mark_rollback_orchestrator::{execute_rollback, get_rollback_status, cancel_rollback};

async fn execute_rollback_cmd(snapshot_id: SnapshotId, auth_token: AuthorizationToken, reason: String) {
    let result = execute_rollback(snapshot_id, auth_token, reason).await;
    match result {
        Ok(op) => println!("Rollback completed: {:?}", op),
        Err(e) => eprintln!("Rollback failed: {}", e),
    }
}
```

## Error Handling

### Exit Codes
```
0   Success
1   General error
2   Invalid arguments
3   Authorization failed
4   Snapshot not found
5   Validation failed
6   Execution failed
7   Timeout
8   Cancelled
9   Recovery needed
```

### Error Output (JSON)
```json
{
  "error": "ValidationFailed",
  "message": "Snapshot health check failed: pool in protection mode",
  "details": {
    "snapshot_id": "uuid",
    "checks": {
      "thin_pool_healthy": false,
      "reserve_maintained": true
    }
  }
}
```

## Security

- Runs as root (required for LVM operations)
- No network services
- No SSH server
- Read-only mount of root LV by default
- Authorization token required for rollback execution
- No credential storage in recovery environment

## Testing

### Unit Tests
- CLI argument parsing
- JSON output formatting
- Configuration loading

### Integration Tests
- Tool availability verification
- LVM command execution
- fsck.ext4 execution
- restic binary execution

### Validation Tests
- Execute rollback from recovery environment
- Collect diagnostics from recovery
- Verify backup/restore from recovery
- Test JSON output format

## Future Enhancements

- Network support for remote diagnostics
- TPM-backed authorization
- Encrypted recovery LV (LUKS)
- Multi-language support
- Web-based recovery UI (optional)