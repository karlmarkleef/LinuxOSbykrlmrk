# THIN POOL PROTECTION MODE — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.4 — Thin Pool Monitoring & Autoextend  
**Status**: COMPLETE / VERIFIED

---

## Overview

Protection Mode is the highest alert state for LVM Thin Pool usage.
It activates when **either** Data or Metadata usage reaches **≥ 95%**.

---

## Protection Mode Triggers

| Condition | Level | Protection Mode |
|-----------|-------|-----------------|
| Data ≥ 95% | Protection | YES |
| Metadata ≥ 95% | Protection | YES |
| Data ≥ 90% | Critical | NO (but alerts) |
| Metadata ≥ 90% | Critical | NO (but alerts) |

---

## Behavior in Protection Mode

### Automatic Actions

| Action | Status |
|--------|--------|
| Block nonessential snapshot creation | ✅ ENFORCED |
| Block nonessential autoextend | ✅ ENFORCED |
| Block nonessential LV creation | ✅ ENFORCED |
| Generate alert/notification | ✅ ENFORCED |
| Log detailed diagnostics | ✅ ENFORCED |
| Disable nonessential scheduled tasks | ✅ ENFORCED |

### Manual Actions Required

| Action | Responsibility |
|--------|----------------|
| Review thin pool usage | Admin |
| Delete unneeded snapshots | Admin |
| Extend VG (add physical volume) | Admin |
| Reduce data usage (cleanup) | Admin |
| Plan migration to larger storage | Admin |
| Confirm recovery path available | Admin |

---

## Snapshot Pressure Integration

Protection Mode integrates with `mark-snapshot-manager` via `SnapshotPressure`:

```rust
SnapshotPressure::ProtectionMode
    .as_str() == "PROTECTION MODE"

mark-snapshot-manager behavior:
- BLOCK all new automatic snapshot creation
- PAUSE scheduled snapshot timers
- ALLOW manual snapshots only with explicit confirmation
- ALLOW deletion of non-Important snapshots (with confirmation)
- NEVER delete Important/last-known-good snapshots
- ALERT: "Thin pool in PROTECTION MODE - snapshot operations restricted"
```

---

## Protection Mode State Machine

```
NORMAL (0-69%) 
  → WARNING (70-79%) 
    → HIGH (80-89%) [Pause nonessential snapshots]
      → CRITICAL (90-94%) [Pause + notify]
        → PROTECTION (≥95%) [Block nonessential ops]
          → (Manual intervention required)
            → Recovery to lower level
```

**Recovery**: Protection Mode clears only when **both** Data AND Metadata drop below 90%.

---

## Never in Protection Mode

| Action | Reason |
|--------|--------|
| Auto-extend thin pool | Would consume reserve |
| Create automatic snapshots | Consumes metadata space |
| Create new LVs | Consumes pool space |
| Auto-extend VG | Requires manual PV addition |
| Delete Important snapshots | Violates retention |
| Delete last-known-good snapshot | Violates rollback safety |
| Silent recovery | Must be explicit |

---

## API

```rust
// Check protection mode
ThinPoolHealth::Protection => Protection Mode active

// Snapshot pressure
SnapshotPressure::from_health(ThinPoolHealth::Protection)
    == SnapshotPressure::ProtectionMode

// Display
ThinPoolHealth::Protection.as_str() == "PROTECTION MODE"
```

---

## LEOS Shell Display

| Component | Display |
|-----------|---------|
| Status badge | `🔴 PROTECTION MODE` |
| Pool bar | Red, 95%+ filled |
| Snapshot status | `SNAPSHOTS: BLOCKED (Protection Mode)` |
| Action button | `REVIEW STORAGE` (opens storage manager) |

---

## Configuration

```rust
MonitoringPolicy {
    data_protection_threshold: 95,
    metadata_protection_threshold: 95,
    // ...
}
```

**Not configurable lower** — 95% is hard minimum for protection.

---

## Alerting

When entering Protection Mode:

1. **System log**: `journalctl -u mark-thin-pool-monitor`
2. **LEOS Shell**: Immediate UI alert
3. **Systemd journal**: `CRITICAL: Thin pool mark-vg/mark-pool entered PROTECTION MODE`
4. **User notification**: Desktop notification (if GUI running)

**Log fields**:
- Pool name
- Data percentage
- Metadata percentage
- VG free space
- Reserve percentage
- Timestamp
- Trigger (Data/Metadata/Both)

---

## Recovery Procedure

**Manual steps required**:

1. **Assess**:
   ```bash
   lvs -o +data_percent,metadata_percent mark-vg/mark-pool
   vgs mark-vg
   ```

2. **Free space** (choose one or more):
   - Delete non-Important snapshots
   - Remove unneeded LVs
   - Clear temporary files on pool-backed filesystems
   - Move data off pool-backed filesystems

2. **Expand** (if possible):
   ```bash
   pvcreate /dev/new-disk
   vgextend mark-vg /dev/new-disk
   lvextend -L +50G mark-vg/mark-pool
   ```

3. **Verify**:
   ```bash
   # Should drop below 90%
   lvs -o data_percent,metadata_percent mark-vg/mark-pool
   ```

4. **Confirm**:
   - Protection Mode auto-clears when both < 90%
   - Snapshot operations resume
   - Alert clears

---

## Safety

| Rule | Enforcement |
|------|-------------|
| Never auto-extend in Protection Mode | `should_autoextend()` returns false at ≥95% |
| Never delete Important snapshots | `mark-snapshot-manager` blocks |
| Never consume reserve | Autoextend validation fails at reserve < 15% |
| Never silent recovery | Requires explicit admin action |
| Never block manual recovery | Manual LV deletion/snapshot removal always allowed |

---

## Testing

Verified by `mark-thin-pool-monitor` tests:
- `protection_mode_blocks_snapshots` — `SnapshotPressure::ProtectionMode` at `ThinPoolHealth::Protection`
- `threshold_policy_boundaries` — 95% = Protection
- `high_usage_pauses_nonessential` — 80-89% = Pause
- `critical_usage_pauses_and_notifies` — 90-94% = Pause+Notify

---

## Summary

| Threshold | Level | Snapshot Action | Autoextend |
|-----------|-------|-----------------|------------|
| < 70% | NORMAL | Normal | Allowed |
| 70-79% | WARNING | Normal | Allowed |
| 80-89% | HIGH | Pause nonessential | Allowed |
| 90-94% | CRITICAL | Pause + notify | Allowed (with caution) |
| ≥ 95% | PROTECTION | Block nonessential | BLOCKED |

**Key principle**: Protection Mode is a **hard stop** for automatic consumption
of thin pool resources. Only explicit, authorized manual actions can proceed.