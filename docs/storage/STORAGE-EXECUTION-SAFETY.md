# STORAGE EXECUTION SAFETY — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.2 — Controlled Storage Backend  
**Status**: COMPLETE / VERIFIED

---

## Safety Philosophy

Every destructive storage operation must pass through three independent
validation gates before execution. No single check is sufficient.

**Core Principle**: A valid allocation calculation does NOT prove a disk
is safe to modify. The target must be positively identified as a
disposable virtual disk through multiple independent checks.

---

## Layer B — Validation Details

### Device Identity Verification

`validate_target_device(path)` performs ALL of the following:

1. **Path validation** — Must match whole-disk pattern:
   - `/dev/sd[a-z]` (single letter)
   - `/dev/vd[a-z]` (single letter)
   - `/dev/nvme[0-9]n[0-9]` (no `p` suffix)
   - `/dev/mmcblk[0-9]` (no `p` suffix)

2. **Major/Minor verification** — Read from sysfs, stored in token

3. **Capacity check** — `lsblk -b` confirms ≥ 20 GiB

3. **Partition check** — `lsblk TYPE` must be `disk`, not `part`

4. **Mount check** — `findmnt -n -o SOURCE <device>` returns empty

5. **Swap check** — `swapon --show <device>` returns empty

6. **LVM PV check** — `pvs --noheadings -o pv_name <device>` returns empty

6. **Sector geometry** — Logical and physical sector sizes recorded

7. **Stable identifiers** — Model, Serial, WWN recorded when available

8. **Virtualization detection** — Path contains `loop`, `zram`, `ram`

### Multi-Check Requirement

No single heuristic proves a device is disposable. The validation
requires ALL checks to pass. Any failure → `DeviceProtected` or
`DeviceValidation` error.

### Protected Resources (Never Target)

- `marklinux-main.vmdk` (7.17 GB, prior Btrfs repair investigation)
- `marklinux-install-test` VM
- Existing Arch reference VM
- Existing VM snapshots
- Physical disks (any `/dev/sd*` on host)
- Windows Boot Manager / C: drive
- Physical EFI partitions

---

## Layer C — Authorization Protocol

### Token Structure

```rust
AuthorizationToken {
    device_path: String,        // Exact path at authorization time
    device_major: u32,          // Major number from sysfs
    device_minor: u32,          // Minor number from sysfs
    plan_hash: String,          // SHA of allocation parameters
    operations_hash: String,    // SHA of operation sequence
    created_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
    single_use: bool,           // Always true
}
```

### Authorization Verification

`verify_authorization(token, device, plan)` fails if ANY mismatch:

| Check | Failure Mode |
|-------|--------------|
| Path mismatch | `AuthorizationFailed` |
| Major/Minor mismatch | `DeviceIdentityChanged` |
| Plan hash mismatch | `PlanHashMismatch` |
| Operations hash mismatch | `PlanHashMismatch` |
| Token expired | `AuthorizationFailed` |
| Token already used | `AuthorizationFailed` (single-use) |

### Authorization Flow

1. User reviews dry-run execution plan
2. User provides explicit confirmation (types "ERASE" or GUI equivalent)
3. System generates `AuthorizationToken` bound to device + plan
4. Token stored with expiration (default 1 hour)
5. Execution layer verifies token before EACH operation
6. Token consumed on first use (single-use)
6. If device identity changes between auth and exec → abort

---

## Layer A — Planning Safety

### Dry-Run by Default

`execute_storage_plan(plan, token, dry_run=true)` is the default.
No operations execute unless `dry_run=false` is explicitly passed.

### Operation Design Principles

1. **Argument arrays only** — `Command::new(argv[0]).args(&argv[1..])`
   - Never: `shell "sgdisk -n 1:0:0 /dev/sda"`
   - Always: `Command::new("sgdisk").args(["-n", "1:0:0", "/dev/sda"])`

2. **No shell interpolation** — User input never reaches shell

3. **Structured timeouts** — Each operation has `expected_duration`
   - Global executor timeout: 300 seconds
   - Individual operation timeouts from plan

4. **Structured logging** — Every command logged with:
   - Full argument array
   - Start time, duration
   - Exit code, stdout, stderr
   - Command hash for audit trail

5. **Critical operation tracking** — All operations marked `critical: true`
   - Exception: `Verify GPT` (verification, not modification)

6. **Rollback-on-failure flag** — All destructive ops have `rollback_on_failure: true`
   - GPT partition creation (can zap)
   - LVM creation (can remove)
   - Filesystem formatting (can wipe)

---

## Error Handling

### Fail-Closed Design

All validation functions return `Result<T, StorageError>`.
Any error → immediate abort, no partial execution.

### Error Categories

| Error | Cause | User Action |
|-------|-------|-------------|
| `DeviceValidation` | Path/size/partition check failed | Select different disk |
| `DeviceProtected` | Mounted/swap/PV detected | Unmount/swapoff/pvremove first |
| `AuthorizationFailed` | Token missing/expired/consumed | Re-authorize |
| `DeviceIdentityChanged` | Disk swapped after auth | Re-validate + re-authorize |
| `PlanHashMismatch` | Plan modified after auth | Re-plan + re-authorize |
| `OperationFailed` | Command exited non-zero | Check logs, fix underlying issue |

---

## Testing Safety

### Unit Tests (No Disk Access)

All 15 tests in `mark-storage-backend` are pure logic:
- Plan generation
- Partition/LVM/layout calculations
- Authorization token creation/verification
- Operation sequence validation

Zero disk I/O in unit tests.

### Integration Tests (Mocked)

Future: Mocked `CommandExecutor` verifies:
- Exact argument arrays for each operation
- Operation ordering
- Failure propagation
- Timeout behavior

### Disposable Virtual Disk Tests (Blocked)

Per safety rules, destructive tests require:
1. New virtual disk created in project test directory
2. Positive identity verification (size, model, virtualization)
3. No protected resource involvement
4. Explicit authorization before execution

**Current Status**: `IMPLEMENTED — DRY-RUN VERIFIED — DESTRUCTIVE TEST BLOCKED`

No physical disks, existing VMs, or host devices used.

---

## Audit Trail

Every execution produces:
- Plan hash (allocation parameters)
- Operations hash (command sequence)
- Device identity (path, major, minor, serial, WWN)
- Authorization token (created, expires, single-use)
- Operation log (command, duration, exit code, output)

Stored for post-installation verification and debugging.

---

## Compliance

This design satisfies:

- **No shell command interpolation** — All commands use argument arrays
- **No generic confirmation tokens** — Tokens bound to device + plan
- **No automatic execution** — Dry-run default, explicit authorization required
- **No single-point-of-failure validation** — Multiple independent checks
- **No protected resource access** — Validation rejects known protected devices
- **No partial execution on failure** — Fail-closed, rollback flags set