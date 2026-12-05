# DMEVENTD INTEGRATION — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.4 — Thin Pool Monitoring & Autoextend  
**Status**: COMPLETE / VERIFIED

---

## Overview

`dmeventd` (device-mapper event daemon) provides kernel-level monitoring of
thin pool events (usage thresholds, metadata errors, etc.) and triggers
autoextend actions.

---

## Arch Linux Package

| Property | Value |
|----------|-------|
| Package | `lvm2` (includes `dmeventd`) |
| Binary | `/usr/sbin/dmeventd` |
| Config | `/etc/lvm/lvm.conf` |
| Service | `dmeventd.service` |
| Generator | None (dmeventd is a daemon, not a generator) |

---

## LVM Configuration for dmeventd

Generated in `/etc/lvm/lvm.conf` by `mark-thin-pool-monitor`:

```ini
# Thin pool autoextend settings
thin_pool_autoextend_threshold = 70
thin_pool_autoextend_percent = 20
thin_pool_metadata_autoextend_threshold = 70
thin_pool_metadata_autoextend_percent = 20

# dmeventd libraries
dmeventd {
    snapshot_library = "libdevmapper-event-lvm2snapshot.so"
    thin_library = "libdevmapper-event-lvm2thin.so"
}

# Activation settings for Mark Linux VG
activation {
    auto_activation_volume_list = [ "mark-vg" ]
    retry_deactivation = 1
    retry_deactivation_timeout = 30
}

# Global settings
global {
    locking_type = 1
    wait_for_locks = 1
    fallback_to_clustered_locking = 1
    fallback_to_local_locking = 1
    locking_dir = "/run/lock/lvm"
    prioritise_write_locks = 1
    abort_on_internal_errors = 0
    detect_internal_vg_cache_corruption = 1
    metadata_read_only = 0
    thin_check_executable = "thin_check"
    thin_check_options = [ "-q" ]
    thin_repair_executable = "thin_repair"
    thin_repair_options = [ "" ]
    thin_dump_executable = "thin_dump"
    thin_dump_options = [ "" ]
}
```

---

## Systemd Service Override

Generated at `/etc/systemd/system/dmeventd.service.d/marklinux.conf`:

```ini
[Unit]
Description=dmeventd for Mark Linux Thin Pool Monitoring
Requires=lvm2-monitor.service
After=lvm2-monitor.service

[Service]
Type=notify
ExecStart=/usr/sbin/dmeventd -f
Restart=on-failure
RestartSec=5
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
```

**Key points**:
- `Requires=lvm2-monitor.service` — ensures LVM activation first
- `Type=notify` — dmeventd supports systemd notification
- `Restart=on-failure` — auto-restart on crash
- `-f` flag — run in foreground (required for Type=notify)

---

## Startup Sequence

1. **Kernel** loads device-mapper modules (`dm_mod`, `dm_thin_pool`)
2. **initramfs** activates `mark-vg` via `lvm2` hook (`vgchange -ay mark-vg`)
3. **systemd** starts `lvm2-monitor.service`
4. **systemd** starts `dmeventd.service` (after lvm2-monitor)
5. **dmeventd** reads `/etc/lvm/lvm.conf`
6. **dmeventd** registers for thin pool events on `mark-vg/mark-pool`
7. **dmeventd** monitors: data usage, metadata usage, errors

---

## Thin Pool Registration

Thin pool is automatically registered with dmeventd when:
- Pool has `autoextend_threshold` set (> 0)
- Pool is activated (`lvchange -ay mark-vg/mark-pool`)
- `dmeventd` is running

**Verification**:
```bash
# Check if pool is monitored
dmsetup info mark-vg/mark-pool

# Check dmeventd status
systemctl status dmeventd

# Check LVM autoextend settings
lvs -o +autoextend_threshold,autoextend_percent mark-vg/mark-pool
```

---

## Monitoring Events

dmeventd monitors these thin pool events:

| Event | Description | Action |
|-------|-------------|--------|
| `THIN_POOL_DATA_THRESHOLD` | Data usage ≥ threshold | Trigger autoextend |
| `THIN_POOL_METADATA_THRESHOLD` | Metadata usage ≥ threshold | Trigger autoextend |
| `THIN_POOL_ERROR` | Pool error (I/O, corruption) | Log error, alert |
| `THIN_POOL_OUT_OF_SPACE` | Pool exhausted | Emergency action |

---

## Detection & Status

```rust
// Detect dmeventd
detect_dmeventd_status() -> DmeventdStatus {
    available: bool,           // binary exists
    binary_path: Option<String>, // /usr/sbin/dmeventd
    version: Option<String>,   // from `dmeventd --version`
    monitoring_active: bool,   // systemctl is-active dmeventd
    config_path: Option<String>, // /etc/lvm/lvm.conf
}
```

---

## Service Management

```bash
# Enable and start
systemctl enable --now dmeventd

# Check status
systemctl status dmeventd

# Restart after config changes
systemctl daemon-reload
systemctl restart dmeventd

# View logs
journalctl -u dmeventd -f
```

---

## LVM2 Monitor Service

`lvm2-monitor.service` (provided by `lvm2` package) handles:
- `vgchange -ay` at boot
- Thin pool activation
- `dmeventd` socket activation
- Periodic pool scanning

**Status check**:
```bash
systemctl status lvm2-monitor
```

---

## Configuration Generation

```rust
// Generate LVM config
generate_lvm_config(policy) -> String

// Write to target root
write_lvm_config(target_root, policy) -> Result

// Generate systemd override
generate_dmeventd_service() -> String

// Write service override
write_dmeventd_service(target_root) -> Result
```

---

## Verification Checklist

| Check | Command | Expected |
|-------|---------|----------|
| dmeventd binary | `which dmeventd` | `/usr/sbin/dmeventd` |
| dmeventd version | `dmeventd --version` | Version string |
| dmeventd service | `systemctl is-active dmeventd` | `active` |
| lvm2-monitor | `systemctl is-active lvm2-monitor` | `active` |
| Thin pool monitored | `lvs -o pool_lv,autoextend_threshold` | `mark-pool 70` |
| Autoextend % | `lvs -o autoextend_percent` | `20` |
| Config syntax | `lvmconfig --typecheck` | No errors |

---

## Troubleshooting

| Symptom | Cause | Fix |
|-------|-------|-----|
| dmeventd not running | Service not enabled | `systemctl enable --now dmeventd` |
| Pool not monitored | Threshold not set | Set `autoextend_threshold = 70` |
| Autoextend not triggering | dmeventd not restarted | `systemctl restart dmeventd` |
| Config errors | Syntax error in lvm.conf | Run `lvmconfig --typecheck` |
| Pool not activated | VG not in auto_activation_volume_list | Add `mark-vg` to list |

---

## Arch Linux Specifics

- `lvm2` package provides both `lvm` and `dmeventd`
- `lvm2-monitor.service` is enabled by default
- `dmeventd.service` is NOT enabled by default (must enable explicitly)
- Generator: `systemd-gpt-auto-generator` (for `/etc/lvm/lvm.conf`)

---

## Verification

Tests verify:
- `dmeventd_service_generation` — Service override contains required directives
- `lvm_config_generation` — Config contains threshold/percent settings
- `detect_dmeventd_status()` — Detects binary, version, active status