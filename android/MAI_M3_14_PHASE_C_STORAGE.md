# MAI M3.14 Phase M3.11-C — VM Storage Policy

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.12):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase defines the VM storage policy for MAI M3.14 Android Runtime deployment using VMware Workstation. All storage decisions are based on the Phase M3.11-A environment inspection and M3.11-B VM reuse assessment.

## 2. Storage Policy Statement

### 2.1 Core Principle

**All Linux installation and testing must occur inside VMware virtual disks, never on physical disks.** No physical disk formatting, partitioning, or modification is permitted under any circumstances.

### 2.2 Storage Locations

| Location | Purpose | Status | Permission Required |
|----------|---------|--------|---------------------|
| `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\` | Primary VM storage (VMX, VMDK, snapshots, ISOs) | Exists (created during Phase B) | No (already exists) |
| `H:\LinuxOSbykrlmrk\tools\marklinux-install-test\` | Existing VM location | Exists | No (read-only) |
| `C:\Program Files\VMware\VMware Workstation\` | VMware Workstation application | Exists | No (read-only) |
| `C:\ProgramData\VMware\` | VMware shared configuration, logs | Exists | No (read-only) |
| `C:\Users\Admin\AppData\Roaming\VMware\` | User-specific VMware configuration | Exists | No (read-only) |
| `C:\Users\Admin\AppData\Local\VMware\` | User-specific VMware logs/cache | Read-only, pre-existing | No (read-only) |

### 2.3 C: Drive Protection

**C: drive is protected.** No project files, VM files, ISO files, temporary data, or configuration changes may be written to C:.

If VMware or Windows requires a component on C::
1. Stop before performing the operation.
2. Identify the exact component.
3. Explain why C: is required.
4. Report expected changes and storage requirements.
5. Request explicit user authorization.

### 2.4 H: Drive Policy

**H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\** is the primary VM storage location. H: must not be formatted or have its existing partitions modified. All new VM files must be stored under `H:\LinuxOSbykrlmrk\`.

## 3. Proposed VM Storage Layout

```
H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\
    └── marklinux-main.vmx          (VM configuration)
    └── marklinux-main.vmdk         (virtual disk, growable, 100 GB max)
    └── marklinux-main.nvram        (NVRAM)
    └── marklinux-main.vmxf         (VM extended config)
    └── marklinux-main.vmsd         (snapshot metadata)
    └── marklinux-main-*.log        (VM logs)
```

### 3.4 Storage Capacity Assessment

| Metric | Value |
|--------|-------|
| H: drive total | 462 GB |
| H: drive used | 348 GB |
| H: drive available | 115 GB |
| Proposed VMDK maximum | 100 GB |
| Estimated actual usage after Arch Linux install | 20-40 GB |

**Storage sufficiency: SUFFICIENT** — 115 GB available on H: drive is more than sufficient for VM storage, ISOs, and MAI project files.

## 6. VMware Default Paths

VMware Workstation stores some configuration on C: by default:

| Path | Contents |
|------|----------|
| `C:\ProgramData\VMware\` | VMware Workstation shared data, logs, VMware KVM, USB Arbitration Service, DHCP/NAT config |
| `C:\Users\Admin\AppData\Roaming\VMware\` | User-specific VMware configuration (`inventory.vmls`, `preferences.ini`) |
| `C:\Users\Admin\AppData\Local\VMware\` | User-specific VMware logs, cache |

**These are system-managed locations and do not require modification.** VMware Workstation installs to `C:\Program Files\VMware\VMware Workstation\` by default, which is standard and does not violate the C: protection policy as long as no project files or VM files are written to C:.

## 7. Storage Policy Rules

| Rule | Description |
|------|-------------|
| R1 | No physical disk formatting, partitioning, or modification |
| R2 | No physical disk writes for Linux installation |
| R3 | All VM files stored on H: drive under `H:\LinuxOSbykrlmrk\MAI\VMs\` |
| R4 | No VMware physical disk passthrough |
| R5 | No deletion of existing VM files, snapshots, or virtual disks |
| R6 | C: drive protected — no project files, VM files, or temporary data on C: |
| R7 | H: drive protected — no formatting or partition modification |
| R8 | Moving VM files requires explicit user authorization |
| R9 | Creating new VMs requires explicit user authorization |
| R10 | Modifying existing VMs requires explicit user authorization |

## 8. Files Created

- `android/MAI_M3_14_PHASE_C_STORAGE.md` — this document

No source code changes in this phase. No disks were formatted, repartitioned, or written to.

## 9. Next Steps

Proceed to Phase M3.11-D — Linux Deployment Plan. Any storage location changes (moving VM files, creating new directories) require explicit user authorization.
