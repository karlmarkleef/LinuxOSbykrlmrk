# MAI M3.11 Phase M3.11-C — VM Storage Policy

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase defines the VM storage policy for MAI M3.11 native Linux deployment using VMware Workstation. All storage decisions are based on the Phase M3.11-A environment inspection and M3.11-B VM reuse assessment.

## 2. Storage Policy Statement

### 2.1 Core Principle

**All Linux installation and testing must occur inside VMware virtual disks, never on physical disks.** No physical disk formatting, partitioning, or modification is permitted under any circumstances.

### 2.2 Storage Locations

| Location | Purpose | Status | Permission Required |
|----------|---------|--------|---------------------|
| `H:\LinuxOSbykrlmrk\MAI\VMs\` | Primary VM storage (VMX, VMDK, snapshots, ISOs) | Does not exist yet | Yes (directory creation) |
| `H:\LinuxOSbykrlmrk\tools\marklinux-install-test\` | Existing VM location | Exists | No (read-only) |
| `C:\Program Files\VMware\VMware Workstation\` | VMware Workstation application | Exists | No (read-only) |
| `C:\ProgramData\VMware\` | VMware shared configuration | Exists | No (read-only) |
| `C:\Users\Admin\AppData\Roaming\VMware\` | User-specific VMware configuration | Exists | No (read-only) |
| `C:\Users\Admin\AppData\Local\VMware\` | User-specific VMware cache/logs | Exists | No (read-only) |

### 2.3 C: Drive Protection

**C: drive is protected.** No project files, VM files, ISO files, temporary data, or configuration changes may be written to C: without explicit user authorization.

If VMware or Windows requires a component on C::
1. Stop before performing the operation.
2. Identify the exact component.
3. Explain why C: is required.
4. Report expected changes and storage requirements.
5. Request explicit user authorization.

### 2.4 H: Drive Policy

**H:\LinuxOSbykrlmrk** is the primary project storage location. H: must not be formatted or have its existing partitions modified. All new VM files must be stored under `H:\LinuxOSbykrlmrk\`.

## 3. Proposed VM Storage Layout

```
H:\LinuxOSbykrlmrk\MAI\VMs\
    └── marklinux-install-test\          (if relocated from tools/)
            ├── marklinux-install-test.vmx
            ├── marklinux-install-test.vmdk
            ├── marklinux-install-test-s001.vmdk through s026.vmdk
            ├── marklinux-install-test.nvram
            ├── marklinux-install-test.vmsd
            ├── marklinux-install-test.vmxf
            └── marklinux-install-test.logs\
```

**Note:** The existing VM resides at `H:\LinuxOSbykrlmrk\tools\marklinux-install-test.vmx`. Per M3.11-C.3, VM files should ideally be stored under `H:\LinuxOSbykrlmrk\MAI\VMs\`. Moving VM files requires explicit user authorization per M3.11 rule 9.

## 4. Storage Capacity Assessment

| Metric | Value |
|--------|-------|
| H: drive total | 462 GB |
| H: drive used | 348 GB |
| H: drive available | 115 GB |
| Existing VM disk allocation | ~13 GB (split segments) |
| Arch Linux ISO | ~1.3 GB |
| Estimated VM disk usage after Arch Linux install | 20-40 GB |

**Storage sufficiency: SUFFICIENT** — 115 GB available on H: drive is more than sufficient for VM storage, ISOs, and MAI project files.

## 5. VMware Default Paths

VMware Workstation stores some configuration on C: by default:
- `C:\ProgramData\VMware\` — Shared configuration, logs, DHCP/NAT settings
- `C:\Users\Admin\AppData\Roaming\VMware\` — VM inventory, preferences
- `C:\Users\Admin\AppData\Local\VMware\` — User logs, custom data, download cache

**These are system-managed locations and do not require modification.** VMware Workstation installs to C:\ by default, which is standard and does not violate the C: protection policy as long as no project files or VM files are written to C:.

## 6. Storage Policy Rules

| Rule | Description |
|------|-------------|
| R1 | No physical disk formatting, partitioning, or modification |
| R2 | No physical disk writes for Linux installation |
| R3 | All VM files stored on H: drive under `H:\LinuxOSbykrlmrk\MAI\VMs\` (or existing location `H:\LinuxOSbykrlmrk\tools\`) |
| R4 | No VMware physical disk passthrough |
| R5 | No deletion of existing VM files, snapshots, or virtual disks |
| R6 | C: drive protected — no project files, VM files, or temporary data on C: |
| R7 | H: drive protected — no formatting or partition modification |
| R8 | Moving VM files requires explicit user authorization |
| R9 | Creating new VMs requires explicit user authorization |
| R10 | Modifying existing VMs requires explicit user authorization |

## 7. Files Created

- `android/MAI_M3_11_PHASE_C_STORAGE.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to.

## 8. Next Steps

Proceed to Phase M3.11-D (Linux Deployment Plan). Any storage location changes (moving VM files, creating new directories) require explicit user authorization.
