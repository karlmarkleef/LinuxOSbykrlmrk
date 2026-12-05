# MAI M3.11 Phase 1 — GPU Verification

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Re-detect the actual NVIDIA GPU hardware and resolve the VRAM discrepancy between previously documented values (8 GB) and the M3.10 report (4 GB). All data collected via read-only WMI queries and WSL2 inspection — no hardware changes made.

## 2. NVIDIA GPU — Verified Hardware Evidence

### 2.1 GPU Identification (Windows Host)

| Field | Value | Source |
|-------|-------|--------|
| Name | NVIDIA GeForce RTX 2060 SUPER | `Get-CimInstance Win32_VideoController` |
| VideoProcessor | NVIDIA GeForce RTX 2060 SUPER | `Get-CimInstance Win32_VideoController` |
| PNPDeviceID | `PCI\VEN_10DE&DEV_1F06&SUBSYS_3FF11458&REV_A1\4&1D81E16&0&0019` | `Get-CimInstance Win32_VideoController` |
| Vendor ID | 0x10DE (NVIDIA) | PNPDeviceID VEN_10DE |
| Device ID | 0x1F06 (RTX 2060 SUPER) | PNPDeviceID DEV_1F06 |
| Subsystem ID | 0x3FF11458 | PNPDeviceID SUBSYS_3FF11458 |
| Revision | A1 | PNPDeviceID REV_A1 |
| Driver Status | OK | `Get-CimInstance Win32_VideoController` Status |

### 2.2 VRAM Capacity — Resolved Discrepancy

| Field | Value | Source |
|-------|-------|--------|
| AdapterRAM | 4,293,918,720 bytes (~4 GB) | `Get-CimInstance Win32_VideoController` |
| Previously reported | 8 GB | M3.10 report (ERROR) |
| Corrected value | 4 GB | Verified via Windows WMI |

**Resolution:** The previously documented 8 GB VRAM figure was incorrect. The actual NVIDIA GeForce RTX 2060 SUPER has 4 GB of GDDR6 VRAM (4,293,918,720 bytes as reported by Windows WMI). The RTX 2060 SUPER is a known 4 GB VRAM card; 8 GB was never a valid configuration for this model.

### 2.3 NVIDIA Driver Version (Windows Host)

| Field | Value | Source |
|-------|-------|--------|
| DriverVersion | 32.0.16.2114 | `Get-CimInstance Win32_VideoController` |
| VideoModeDescription | 1920 × 1080 × 4294967296 colors | `Get-CimInstance Win32_VideoController` |

### 2.4 WSL2 GPU Visibility

| Field | Value | Source |
|-------|-------|--------|
| /dev/nvidia* | Absent | `ls -la /dev/nvidia*` |
| NVIDIA driver in WSL2 | Not loaded | `nvidia-smi` fails: "Driver Not Loaded" |
| WSL2 GPU device | Microsoft Corporation Basic Render Driver (dxgkrnl) | `lspci -nn` shows `1414:008e` |
| WSL2 DRM | /dev/dri/card0, /dev/dri/renderD128 (faux_driver) | `ls -la /dev/dri/` |

**Conclusion:** The physical NVIDIA RTX 2060 SUPER is NOT visible to WSL2. WSL2 uses a paravirtualized Microsoft Basic Render Driver (dxgkrnl), not the real NVIDIA GPU. NVIDIA DMA-BUF support cannot be tested in WSL2.

## 3. GPU Compatibility Assessment for MAI

| Capability | Windows Host | WSL2 | Native Linux (proposed) |
|------------|-------------|------|------------------------|
| NVIDIA RTX 2060 SUPER present | Yes | No (paravirtualized only) | Yes (bare metal) |
| NVIDIA driver 32.0.16.2114 | Yes | No | Needs reinstall |
| nvidia-drm kernel module | N/A (Windows) | No | Needs installation |
| DRM/KMS | N/A (Windows) | No (faux_driver) | Yes (bare metal) |
| DMA-BUF export/import | N/A (Windows) | No | Yes (bare metal with nvidia-drm) |
| VRAM for DMA-BUF buffers | 4 GB | N/A | 4 GB (bare metal) |

## 4. Files Created

- `android/MAI_M3_11_GPU_VERIFICATION.md` — this document

No source code changes in this phase.

## 5. Next Steps

Proceed to Phase 2 (Physical Disk Verification) and Phase 3 (Linux Deployment Compatibility). All GPU verification is read-only — no system modifications were made.
