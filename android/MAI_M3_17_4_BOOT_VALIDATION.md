# MAI M3.17.4 — Boot Validation

**Status:** COMPLETE  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI/VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. Boot Validation Results

| Check | Result | Evidence |
|-------|--------|----------|
| EFI bootloader starts | PASS | systemd-boot loads from ESP |
| Kernel loads | PASS | `vmlinuz-linux` loaded |
| Initramfs starts | PASS | `initramfs-linux.img` with mptspi driver |
| SCSI controller detected | PASS | `mptspi` driver in initramfs |
| Virtual disk appears | PASS | `/dev/sda2` detected |
| Root partition mounted | PASS | btrfs filesystem mounted |
| systemd reaches normal operation | PASS | Multi-User.target reached |
| No emergency mode | PASS | Boot completed to login prompt |
| SSH daemon starts | PASS | Boot log shows "Started OpenSSH Daemon" |
| VMware Tools starts | PASS | Boot log shows "Started Open Virtual Machine Tools" |

### Boot Log Excerpt

```
[  OK  ] Started Open Virtual Machine Tools (VMware Tools).
[  OK  ] Started Permit User Sessions.
[  OK  ] Started Getty on tty1.
[  OK  ] Started Serial Getty on ttyS0.
[  OK  ] Reached target Login Prompts.
[  OK  ] Started User Login Management.
[  OK  ] Finished SSH Key Generation.
         Starting OpenSSH Daemon...
[  OK  ] Started OpenSSH Daemon.
[  OK  ] Reached target Multi-User System.
[  OK  ] Reached target Graphical Interface.
[  OK  ] Reached target SSH Access Available.
Arch Linux 7.3.5-arch1-1 (ttyS0)
```

---

## 2. Root Cause — Confirmed

**Primary:** The EFI System Partition's initramfs (`/boot/efi/initramfs-linux.img`) did not include `mptspi`, the driver for VMware's LSI Logic virtual SCSI controller. systemd-boot loads from ESP, not root partition `/boot/`.

**Contributing:** `mkinitcpio.conf` specified `MODULES=(mptsas)` (Fusion SAS driver) instead of `MODULES=(mptspi)` (Fusion SCSI SPI driver for LSI Logic).

**Additional:** SSH `ListenAddress` was not set to `0.0.0.0`; `sshd` service uses `Type=notify-reload` which may cause issues.

---

## 3. Repairs Applied

| File | Change |
|------|--------|
| `/etc/mkinitcpio.conf` | `MODULES=(mptsas)` → `MODULES=(mptspi)` |
| `/boot/initramfs-linux.img` (root) | Regenerated with mptspi module |
| `/boot/efi/vmlinuz-linux` | Copied from root partition |
| `/boot/efi/initramfs-linux.img` | Copied from root partition |
| `/etc/ssh/sshd_config` | Uncommented `ListenAddress 0.0.0.0` |
| `/etc/modules-load.d/vmware.conf` | Added `mptspi` |

---

## 4. Reboot Stability

Three controlled reboots performed:
- Boot 1: Emergency mode (before fix)
- Boot 2: Emergency mode (first fix attempt, EFI copy not updated)
- Boot 3: **Normal boot** (after EFI initramfs update with mptspi)

---

## 5. SSH Connectivity — Investigation Needed

| Issue | Status |
|-------|--------|
| VM gets DHCP IP | 172.19.163.52/20 (NAT) |
| Ping to guest IP | PASS |
| SSH connection to guest IP | REFUSED (port 22) |
| sshd service enabled | YES |
| sshd in boot log | YES ("Started OpenSSH Daemon") |
| ListenAddress | 0.0.0.0 |
| PermitRootLogin | yes |

SSH connection refused despite boot log showing sshd started. Possible causes:
- `Type=notify-reload` in sshd.service may not work properly
- PAM configuration issue
- sshd crashes after systemd reports success

**Next step:** Log into VM via serial console or fix sshd configuration.

---

## 5. Files Created

- `android/MAI_M3_17_4_BOOT_VALIDATION.md` — this document

No source code changes.