# MAI M3.15.5 — Binder, IPC and Android System Services

**Status:** PLANNED — AWAITING ARCH LINUX BOOT AND BINDER KERNEL MODULES  
**Date:** 2026-11-20  
**Dependency:** Arch Linux installed inside marklinux-main VM, binder/ashmem kernel modules

---

## 1. Scope

Establish the IPC architecture distinguishing between MAI Unix-domain SOCK_SEQPACKET IPC and Android Binder IPC. Implement MAI-side IPC integration and tests.

## 2. IPC Architecture

### 2.1 Two Separate IPC Systems

| System | Purpose | Transport | Authentication |
|--------|---------|-----------|----------------|
| MAI SOCK_SEQPACKET IPC | DMA-BUF fd transfer from Android agent to host | Unix domain socket, SCM_RIGHTS | SO_PEERCRED (UID/GID) |
| Android Binder IPC | Android system service communication | /dev/binder, binder transactions | Binder UID verification |

They are NOT interchangeable and serve different purposes.

### 2.2 MAI SOCK_SEQPACKET IPC (Existing, Implemented)

Already implemented in `mai-graphics-bridge/src/android_dmabuf.rs` and `android_listener.rs`:
- 48-byte MAI protocol v1 header
- SCM_RIGHTS fd transfer
- SO_PEERCRED verification
- Bounded queue between listener and dispatcher
- Graphics service consumer for DMA-BUF presentation

**Status: IMPLEMENTED AND UNIT TESTED** (but not runtime-tested without Android agent)

### 2.3 Android Binder IPC (Blocked by Kernel)

| Component | Status | Blocker |
|-----------|--------|---------|
| /dev/binder | NOT AVAILABLE | binder_linux kernel module not loaded |
| /dev/binderfs | NOT AVAILABLE | binderfs not mounted |
| /dev/ashmem | NOT AVAILABLE | ashmem_linux kernel module not loaded |
| Binder transactions | NOT TESTED | No binder device |
| Service registration | NOT TESTED | No binder |
| Service discovery | NOT TESTED | No binder |
| BinderFS mount | NOT TESTED | No binderfs |

**Status: BLOCKED BY KERNEL** — Requires `binder_linux-dkms` and `ashmem-linux-dkms` kernel modules installed and loaded.

## 3. Binder Integration Plan

When kernel modules are available:

1. Install `binder_linux-dkms` and `ashmem-linux-dkms` from AUR
2. Load modules: `modprobe binder_linux`, `modprobe ashmem_linux`
3. Verify devices: `/dev/binder`, `/dev/ashmem`, `/sys/fs/binder`
4. Implement Binder service discovery client
5. Implement Binder transaction sender/receiver
6. Add unit tests for Binder IPC

## 4. Files Created

- `android/MAI_M3_15_5_BINDER_IPC_STATUS.md` — this document

No source code changes in this phase.