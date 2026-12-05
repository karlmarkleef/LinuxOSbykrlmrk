# MAI M3.11 Phase M3.11-A — Read-Only Environment Inspection

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase performs read-only inspection of the VMware Workstation installation and existing virtual machine. No modifications, installations, or disk operations were performed. Per M3.11 safety rules, no physical disk formatting, partitioning, or modification was performed.

## 2. VMware Workstation Installation

| Component | Value | Source |
|-----------|-------|--------|
| Installation path | `C:\Program Files\VMware\VMware Workstation\` | File system scan |
| vmware.exe | Present (2,169,776 bytes) | File system scan |
| vmrun.exe | Present (653,232 bytes) | File system scan |
| VMware NAT Service | Running | `Get-Service` |
| VMware Autostart Service | Stopped | `Get-Service` |

**Configuration directories on C: (read-only observation):**

| Directory | Purpose |
|-----------|---------|
| `C:\ProgramData\VMware\` | VMware Workstation shared data, logs, VMware KVM, USB Arbitration Service, DHCP/NAT config |
| `C:\Users\Admin\AppData\Roaming\VMware\` | User-specific VM inventory (`inventory.vmls`), preferences (`preferences.ini`) |
| `C:\Users\Admin\AppData\Local\VMware\` | User-specific VMware logs, custom data, download cache |

**No VMware configuration or cache paths were modified.** All observed paths are on C: and are read-only observations.

## 3. Existing Virtual Machine: marklinux-install-test

| Field | Value | Source |
|-------|-------|--------|
| VMX path | `H:\LinuxOSbykrlmrk\tools\marklinux-install-test.vmx` | File system scan |
| Display name | "MarkLinux installer test" | VMX `displayName` |
| Registered in VMware inventory | Yes (ItemID 9) | `C:\Users\Admin\AppData\Roaming\VMware\inventory.vmls` |
| Guest OS | other6xlinux-64 | VMX `guestOS` |
| vCPUs | 8 | VMX `numvcpus` |
| vCPUs cores per socket | 2 | VMX `cpuid.coresPerSocket` |
| RAM | 16384 MB (16 GB) | VMX `memsize` |
| Firmware | EFI | VMX `firmware` |
| Virtual disk controller | LSI Logic SCSI (scsi0) | VMX `scsi0.virtualDev` |
| Virtual disk | `marklinux-install-test.vmdk` (split, 26+ files) | VMX `scsi0:0.fileName` |
| SATA CD-ROM 0 | `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_021.iso` | VMX `sata0:0.fileName` |
| SATA CD-ROM 1 | `H:\LinuxOSbykrlmrk\tools\marklinux-new.iso` | VMX `sata3:29.fileName` |
| Network | NAT (ethernet0, e1000) | VMX `ethernet0.*` |
| Sound | Present (auto-detect) | VMX `sound.*` |
| USB | Present (hub + HID) | VMX `usb.*` |
| SVGA VRAM | 256 MB | VMX `svga.vramSize` |
| Clean shutdown | TRUE | VMX `cleanShutdown` |
| workingDir | "." (same directory as VMX) | VMX `workingDir` |
| VMX version | 8 | VMX `config.version` |
| Virtual hardware version | 22 | VMX `virtualHW.version` |

### 3.1 Virtual Disk Files

The VM uses a split virtual disk `marklinux-install-test.vmdk` with 27 segment files:

| File | Size | Last Modified |
|------|------|---------------|
| marklinux-install-test.vmdk | 1,866 bytes | 11/14/2026 3:39 PM |
| marklinux-install-test-s001.vmdk through s026.vmdk | 524,288 bytes each (s026: 131,072 bytes) | 11/14/2026 3:29 PM |

**Total allocated virtual disk space:** Approximately 13 GB (26 × 512 KB + 128 KB segments, pre-allocated sparse files).

### 3.2 VM Ancillary Files

| File | Size | Purpose |
|------|------|---------|
| marklinux-install-test.nvram | 270,840 bytes | BIOS/EFI NVRAM |
| marklinux-install-test.vmsd | 0 bytes | Snapshot metadata (empty) |
| marklinux-install-test.vmxf | 277 bytes | VM extended config (VMId reference only) |
| marklinux-install-test.vmx.lck | 0 bytes | VM lock file |
| marklinux-install-test-0/1/2.scoreboard | ~7.8 KB each | Performance scoreboard files |

## 4. Available ISO Images

| ISO Path | Size | Last Modified | Notes |
|----------|------|---------------|-------|
| `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` | 1,317,568,512 bytes (~1.3 GB) | 11/14/2026 | Arch Linux installation ISO |
| `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_021.iso` | 1,955,266,560 bytes (~1.9 GB) | 11/16/2026 | Currently attached to VM SATA 0 |
| `H:\LinuxOSbykrlmrk\tools\marklinux-new.iso` | 1,927,413,760 bytes (~1.9 GB) | 11/14/2026 | Currently attached to VM SATA 1 |
| Multiple archived ISOs | Various | Various | In `H:\LinuxOSbykrlmrk\builds\archive\` and `H:\LinuxOSbykrlmrk\builds\iso\` |

## 5. H: Drive Storage

| Metric | Value |
|--------|-------|
| Total size | 462 GB |
| Used | 348 GB |
| Available | 115 GB |
| Usage | 76% |

**H:\LinuxOSbykrlmrk\MAI\VMs**: Does **not** exist (verified via `Test-Path` returning False).

## 6. VMware Configuration Paths on C:

| Path | Contents |
|------|----------|
| `C:\ProgramData\VMware\` | logs, VMware KVM, VMware USB Arbitration Service, VMware Workstation, vnckeymap, vmnetdhcp.conf, vmnetnat.conf |
| `C:\Users\Admin\AppData\Roaming\VMware\` | inventory.vmls (8 registered VMs), preferences.ini, ovftool_SSLDB |
| `C:\Users\Admin\AppData\Local\VMware\` | workstation.log, workstationUploadedData.log, vmware-custData-*, vmware-download-* |

**No C: modifications were performed.** All paths were read-only observations.

## 7. Files Created

- `android/MAI_M3_11_PHASE_A_ENVIRONMENT_INSPECTION.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to. No VMs were started or modified.

## 8. Next Steps

Proceed to Phase M3.11-B (VM Reuse Assessment) to evaluate whether `marklinux-install-test` can be reused for Arch Linux deployment.
