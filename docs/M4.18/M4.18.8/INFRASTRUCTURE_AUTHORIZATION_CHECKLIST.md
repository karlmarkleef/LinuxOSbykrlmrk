# M4.18.8 — Infrastructure Authorization Checklist

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ CHECKLIST COMPLETE

---

## Executive Summary

This checklist documents all infrastructure changes requiring explicit authorization before proceeding with M4.18.9+ implementation. Each item requires explicit approval before execution.

---

## Authorization Matrix

| # | Change | Type | Risk | Authorization Required | Status |
|---|--------|------|------|------------------------|--------|
| 1 | Expand H: drive to ≥350 GiB | Storage | High | Explicit admin approval | ❌ Pending |
| 2 | Build custom kernel with Binder | Kernel | Critical | Explicit admin approval | ❌ Pending |
| 3 | Install Weston compositor | Software | Medium | Standard approval | ❌ Pending |
| 4 | Install LXC + lxcbr0 | Software | Medium | Standard approval | ❌ Pending |
| 5 | Load binder_linux kernel module | Kernel | Critical | Explicit admin approval | ❌ Pending |
| 6 | Mount binderfs | Filesystem | Critical | Explicit admin approval | ❌ Pending |
| 8 | Provision LXC container | Container | High | Explicit admin approval | ❌ Pending |
| 9 | Clone 46 AOSP modules | Source | High | Standard approval | ❌ Pending |
| 10 | Build AOSP minimal userspace | Build | High | Standard approval | ❌ Pending |
| 11 | Provision LXC container with Android | Container | High | Explicit admin approval | ❌ Pending |
| 12 | Configure binderfs in container | Container | Critical | Explicit admin approval | ❌ Pending |
| 13 | Configure vsock for DMA-BUF/audio/input | Network | High | Standard approval | ❌ Pending |
| 14 | Install Weston compositor | Software | Medium | Standard approval | ❌ Pending |
| 14 | Configure Wayland compositor for MAI | Graphics | High | Standard approval | ❌ Pending |

---

## Detailed Authorization Requests

### 1. H: Drive Expansion (≥350 GiB Free)

| Field | Detail |
|-------|--------|
| **Current** | 77.8 GiB free on H: |
| **Required** | ≥ 350 GiB free |
| **Gap** | 272.2 GiB |
| **Risk** | Cannot build AOSP minimal userspace |
| **Action** | Extend H: partition or add dedicated NVMe/SSD |
| **Authorization** | **REQUIRED** - Physical storage change |
| **Risk if denied** | Cannot build AOSP, blocks M4.18.9+ |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 2. Custom Kernel Build with Binder Support

| Field | Detail |
|-------|--------|
| **Current Kernel** | 6.18.54.1-microsoft-standard-WSL2 (no Binder) |
| **Target Kernel** | Linux 6.6 LTS or 6.12 LTS |
| **Required Config** | `CONFIG_ANDROID_BINDER_IPC=y`<br>`CONFIG_ANDROID_BINDERFS=y`<br>`CONFIG_ASHMEM=y`<br>`CONFIG_FS_BINDER=y` |
| **Build Method** | Custom kernel compile + install |
| **Authorization** | **REQUIRED** - Kernel modification |
| **Risk if denied** | No Binder IPC, Android runtime impossible |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 3. Install Weston Compositor

| Field | Detail |
|-------|--------|
| **Package** | `weston` (Debian/Ubuntu package) |
| **Config** | `/etc/xdg/weston/weston.ini` for headless mode |
| **Dependencies** | `libwayland-dev`, `libdrm-dev`, `libgbm-dev` (✅ installed) |
| **Authorization** | Standard software install |
| **Risk if denied** | No Wayland compositor → no graphics output |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 4. LXC Installation & Bridge Setup

| Field | Detail |
|-------|--------|
| **Packages** | `lxc`, `lxc-templates`, `bridge-utils` |
| **Bridge** | `lxcbr0` (10.0.0.1/24) |
| **Command** | `lxc-net start` |
| **Authorization** | Standard software install |
| **Risk if denied** | No container networking, no container deployment |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 5. Binder Kernel Module & binderfs

| Field | Detail |
|-------|--------|
| **Module** | `binder_linux` (CONFIG_ANDROID_BINDER_IPC) |
| **Filesystem** | `binderfs` (CONFIG_ANDROID_BINDERFS) |
| **Mount** | `mount -t binder binder /dev/binder` |
| **Devices** | `/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder` |
| **Authorization** | **REQUIRED** - Kernel module + filesystem mount |
| **Risk if denied** | No Binder IPC → Android runtime impossible |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 6. Load binder_linux Kernel Module

| Field | Detail |
|-------|--------|
| **Module** | `binder_linux` |
| **Command** | `modprobe binder_linux` |
| **Persistence** | Add to `/etc/modules` |
| **Verification** | `lsmod | grep binder` |
| **Authorization** | **REQUIRED** - Kernel module load |
| **Risk if denied** | No Binder device nodes, Android IPC impossible |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 7. Mount binderfs

| Field | Detail |
|-------|--------|
| **Filesystem** | `binderfs` |
| **Mount Point** | `/dev/binder` |
| **Command** | `mount -t binder binder /dev/binder` |
| **Persistence** | Add to `/etc/fstab`: `binder /dev/binder binder defaults 0 0` |
| **Authorization** | **REQUIRED** - Filesystem mount |
| **Risk if denied** | No binderfs → no binder devices in container |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 7. LXC Container Provisioning

| Field | Detail |
|-------|--------|
| **Container Name** | `marklinux-android` |
| **Base Image** | Ubuntu 22.04 (jammy) or Waydroid image |
| **Architecture** | amd64 |
| **Rootfs** | `/var/lib/lxc/marklinux-android/rootfs` |
| **Configuration** | binderfs mounts, vsock, binderfs, device nodes |
| **Authorization** | **REQUIRED** - Container creation |
| **Risk if denied** | No Android userspace container |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 8. Binderfs in Container

| Field | Detail |
|-------|--------|
| **Mounts** | `/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder` |
| **Method** | LXC mount entries + container init script |
| **Devices** | `/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder` |
| **Authorization** | **REQUIRED** - Device access in container |
| **Risk if denied** | No Binder IPC in container |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 8. vsock Configuration for MAI Channels

| Channel | Port | Direction | Purpose |
|---------|------|-----------|---------|
| DMA-BUF | 10001 | Container → Host | Graphics frames |
| Audio | 10002 | Bidirectional | PCM streams |
| Input | 10003 | Container → Host | Input events |
| Binder | 10004 | Bidirectional | Binder IPC |

| Field | Detail |
|-------|--------|
| **Protocol** | virtio-vsock (AF_VSOCK) |
| **Host CID** | `VMADDR_CID_HOST` (2) |
| **Container CID** | Dynamic (assigned by host) |
| **Authorization** | Standard network config |
| **Risk if denied** | No DMA-BUF, audio, input, Binder bridging |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 9. AOSP Source Clone (46 Modules)

| Field | Detail |
|-------|--------|
| **Modules** | 46 AOSP repositories |
| **Source Size** | ~3.05 GB (shallow) |
| **Build Output** | ~4.5 GB |
| **Storage Needed** | ≥ 350 GiB free (recommended) |
| **Command** | `repo init -u https://android.googlesource.com/platform/manifest -b android-14.0.0_r30 --depth=1 --partial-clone --clone-filter=blob:limit=10M` |
| **Sync Command** | `repo sync -j8 [46 project paths...]` |
| **Authorization** | Standard source download |
| **Storage Risk** | Current 77.8 GiB free - INSUFFICIENT |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 10. Minimal AOSP Build (46 Modules)

| Field | Detail |
|-------|--------|
| **Modules** | 46 (art, bionic, frameworks/base, frameworks/native, frameworks/av, hardware/interfaces, hardware/libhardware, system/libhwbinder, system/libvintf, system/libbase, system/libutils, system/libcutils, system/liblog, system/libcutils, system/sepolicy, external/zlib, external/openssl, external/toybox, system/sepolicy, external/kernel-headers, external/libcxx, external/libc++abi, external/llvm, external/clang, external/rust, prebuilts/clang, prebuilts/rust, prebuilts/build-tools, prebuilts/ndk, prebuilts/cmake, prebuilts/python, build/soong, build/blueprint, build/kati, build/make, development, system/extras, system/security, external/selinux, external/libselinux, external/libsepol, external/zlib, external/openssl, external/toybox, system/extras, system/security) |
| **Build Targets** | `libart libbionic libbase libutils libcutils liblog libnativehelper framework services surfaceflinger gralloc audioflinger inputflinger libbinder libhwbinder libvintf servicemanager installd zygote init toolbox toybox` |
| **Storage** | ~13 GB min, 26 GB comfortable |
| **Time** | 2-6 hours on 8-core |
| **Authorization** | Standard build |
| **Storage Risk** | Current 77.8 GiB free - NEEDS EXPANSION |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 11. LXC Container Provisioning

| Field | Detail |
|-------|--------|
| **Name** | `marklinux-android` |
| **Base** | Ubuntu 22.04 (jammy) or Waydroid image |
| **Arch** | amd64 |
| **Config** | binderfs mounts, vsock, device nodes |
| **Storage** | ~4 GB rootfs + 2 GB data |
| **Authorization** | **REQUIRED** - Container creation |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 12. Container Binderfs Configuration

| Field | Detail |
|-------|--------|
| **Mounts** | `/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder` |
| **LXC Config** | `lxc.mount.entry = /dev/binder dev/binder none bind,create=file 0 0` etc. |
| **Devices** | cgroup devices.allow for 512, 10:232, 10:233, 10:241 |
| **Authorization** | **REQUIRED** - Device access in container |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 13. Container vsock Configuration

| Channel | Port | Direction | Purpose |
|---------|------|-----------|---------|
| DMA-BUF | 10001 | Container → Host | Graphics frames |
| Audio | 10002 | Bidirectional | PCM streams |
| Input | 10003 | Container → Host | Input events |
| Binder | 10004 | Bidirectional | Binder IPC |

| Field | Detail |
|-------|--------|
| **Protocol** | virtio-vsock (AF_VSOCK) |
| **Host CID** | `VMADDR_CID_HOST` (2) |
| **Container CID** | Dynamic |
| **Authorization** | Standard network config |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 14. Weston Compositor Installation

| Field | Detail |
|-------|--------|
| **Package** | `weston` (Debian/Ubuntu) |
| **Config** | `/etc/xdg/weston/weston.ini` headless mode |
| **Dependencies** | `libwayland-dev`, `libdrm-dev`, `libgbm-dev` (✅ installed) |
| **Authorization** | Standard software install |
| **Risk if denied** | No Wayland compositor → no graphics output |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

### 14. MAI Graphics Bridge Wayland Integration

| Field | Detail |
|-------|--------|
| **Protocols** | `wl_compositor`, `wl_surface`, `zwp_linux_dmabuf_v1`, `wl_drm`, `wp_presentation_time`, `wp_viewporter` |
| **Compositor** | Weston (headless mode) |
| **Protocol** | Wayland over vsock/Unix socket |
| **Authorization** | Standard graphics config |
| **Risk if denied** | No graphics output → no window display |

**Approval Required:** [ ] Authorized | [ ] Denied | [ ] Deferred

---

## Authorization Summary

| # | Item | Risk if Denied | Authorization Level |
|---|------|----------------|---------------------|
| 1 | H: Drive Expansion | Cannot build AOSP | **REQUIRED** |
| 2 | Custom Kernel with Binder | Android runtime impossible | **REQUIRED** |
| 3 | Weston Compositor | No graphics output | **REQUIRED** |
| 4 | LXC + Bridge | No container networking | **REQUIRED** |
| 5 | binder_linux module | No Binder IPC | **REQUIRED** |
| 6 | binderfs mount | No binder devices | **REQUIRED** |
| 7 | LXC Container | No Android userspace | **REQUIRED** |
| 8 | Container binderfs | No container Binder | **REQUIRED** |
| 8 | vsock channels | No graphics/audio/input/binder | **REQUIRED** |
| 9 | AOSP Clone | No source to build | **REQUIRED** |
| 10 | AOSP Build | No Android userspace | **REQUIRED** |
| 11 | LXC Container | No Android runtime | **REQUIRED** |
| 12 | Container binderfs | No container Binder | **REQUIRED** |
| 12 | vsock channels | No graphics/audio/input/binder | **REQUIRED** |
| 14 | Weston | No compositor | **REQUIRED** |
| 14 | MAI Wayland Integration | No graphics bridge | **REQUIRED** |

---

## Authorization Summary

| Authorization Level | Count | Status |
|---------------------|-------|--------|
| **REQUIRED (Critical)** | 7 | ❌ All Pending |
| **REQUIRED (High)** | 5 | ❌ All Pending |
| **Standard** | 2 | ❌ All Pending |

**Total Items Requiring Authorization: 14**

---

## Authorization Workflow

1. **Submit this checklist** to system administrator
2. **Review each item** with technical lead
3. **Grant/deny** each authorization explicitly
4. **Document decisions** with timestamps
5. **Proceed only** after all REQUIRED items authorized
6. **Document any deviations** with justification

---

## Signature Block

| Role | Name | Signature | Date |
|------|------|-----------|------|
| System Administrator | | | |
| Security Officer | | | |
| Technical Lead | | | |
| Project Manager | | | |

---

*This checklist must be completed before any M4.18.9+ infrastructure work begins.*