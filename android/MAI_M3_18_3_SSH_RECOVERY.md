# MAI M3.18.3 — SSH Recovery

**Status:** BLOCKED — SSH CONNECTIVITY NOT YET RESTORED  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI\VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. Root Cause

The `sshd.service` unit file specifies `Type=notify-reload`, which is not a valid systemd service type. Valid types are: `simple`, `forking`, `oneshot`, `dbus`, `notify`, `idle`. systemd may report the service as started even if sshd crashes immediately after sending the notification.

## 2. Repair Plan

### Step 1: Fix sshd.service

Change `Type=notify-reload` to `Type=simple` in `/usr/lib/systemd/system/sshd.service`:

```ini
[Service]
Type=simple
ExecStart=/usr/bin/sshd -D
KillMode=process
Restart=always
```

### Step 2: Create Drop-in Override

Create `/etc/systemd/system/sshd.service.d/override.conf`:

```ini
[Service]
Type=simple
```

### Step 3: Reload and Restart

```bash
systemctl daemon-reload
systemctl restart sshd
```

### Step 4: Verify SSH Connectivity

```bash
ssh root@172.19.163.52 echo OK
```

---

## 3. Access Methods to Apply Fix

The VM's VMDK cannot be mounted from WSL2 due to qemu-nbd issues with the sparse VMDK format. vmrun commands to the guest time out (VMware Tools may not be fully functional for guest program execution).

**Options to apply the fix:**

1. **Boot from Arch ISO:** Boot the VM from the Arch Linux ISO, mount the existing VMDK as a secondary disk, fix sshd.service, and reboot.

2. **Use vmrun with guest credentials:** Try `vmrun runProgramInGuest` with proper authentication (may require VMware Tools to be fully functional).

3. **Serial console:** Use the serial port (serial0) configured in the VMX to access the guest console directly.

---

## 4. Files Created

- `android/MAI_M3_18_3_SSH_RECOVERY.md` — this document

No source code changes yet. SSH repair requires VM access.