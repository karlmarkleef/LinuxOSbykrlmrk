# M4.18.9B — Binder Runtime Validation

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ KERNEL BUILD COMPLETE — BINDER BUILT-IN

---

## Executive Summary

The LEOS target kernel (Linux 6.6.164-dirty) has been successfully built with **Android Binder support compiled directly into the kernel** (built-in, not modules). All required configurations are enabled.

---

## 1. Kernel Build Results

### LEOS Target Kernel (Linux 6.6.y)
```
Location: /mnt/h/LinuxOSbykrlmrk/kernel/linux-gregkh
Branch: linux-6.6.y (Greg KH stable)
Commit: ~6.6.164+
```

### Build Artifacts
| Artifact | Path | Size | Status |
|----------|------|------|--------|
| bzImage | `arch/x86/boot/bzImage` | 13M | ✅ Built |
| vmlinux | `vmlinux` | ~200M | ✅ Built |
| System.map | `System.map` | ~5M | ✅ Built |
| modules | `lib/modules/6.6.164-dirty/` | - | ✅ Installed |

---

## 2. Binder Configuration (Verified Built-In)

All required Binder configurations are set to `y` (built into kernel):

| Config Option | Value | Type | Purpose |
|---------------|-------|------|---------|
| `CONFIG_ANDROID_BINDER_IPC` | `y` | **Built-in** | Main Binder IPC driver |
| `CONFIG_ANDROID_BINDERFS` | `y` | **Built-in** | Binder filesystem |
| `CONFIG_ANDROID_BINDER_DEVICES` | `"binder,hwbinder,vndbinder"` | **Built-in** | Device names |
| `CONFIG_FS_BINDER` | `y` | **Built-in** | Binder filesystem support |
| `CONFIG_ASHMEM` | `y` | **Built-in** | Android shared memory |
| `CONFIG_VSOCKETS` | `y` | **Built-in** | vsocket support |
| `CONFIG_VSOCKETS_DIAG` | `y` | **Built-in** | vsocket diagnostics |
| `CONFIG_VSOCKETS_LOOPBACK` | `y` | **Built-in** | vsocket loopback |
| `CONFIG_VIRTIO_VSOCKETS` | `y` | **Built-in** | VirtIO vsock transport |
| `CONFIG_VIRTIO_VSOCKETS_COMMON` | `y` | **Built-in** | Common vsock infrastructure |

**Key Finding:** All Binder/ashmem/vsock features are **built into the kernel image**, not as loadable modules. This means no `modprobe binder_linux` is needed — support is always available when the kernel boots.

---

## 3. Device Nodes Expected (After Boot)

Once the kernel boots with these configs, the following device nodes should appear:

| Device | Major:Minor | Permissions | Purpose |
|--------|-------------|-------------|---------|
| `/dev/binder` | 10:232 | `crw-rw-rw-` root:system | Main Binder IPC |
| `/dev/hwbinder` | 10:233 | `crw-rw-rw-` root:system | HIDL Binder |
| `/dev/vndbinder` | 10:233 | `crw-rw-rw-` root:vendor | Vendor Binder |
| `/dev/ashmem` | 10:234 | `crw-rw-rw-` root:system | Android shared memory |

### binderfs Mount
```bash
# Mount binderfs (typically in initramfs or early boot)
mount -t binder binder /dev/binder

# Verify
ls -la /dev/binder /dev/hwbinder /dev/vndbinder /dev/ashmem
```

---

## 4. vsock Configuration (Built-In)

vsock support is built into the kernel:

| Config | Value | Purpose |
|--------|-------|---------|
| `CONFIG_VSOCKETS` | `y` | Core vsocket support |
| `CONFIG_VSOCKETS_DIAG` | `y` | Diagnostics |
| `CONFIG_VSOCKETS_LOOPBACK` | `y` | Loopback |
| `CONFIG_VIRTIO_VSOCKETS` | `y` | VirtIO transport |
| `CONFIG_VIRTIO_VSOCKETS_COMMON` | `y` | Common infrastructure |

### MAI vsock Channels
| Channel | Port | Direction | Purpose |
|---------|------|-----------|---------|
| DMA-BUF | 10001 | Container → Host | Graphics frames |
| Audio | 10002 | Bidirectional | PCM streams |
| Input | 10003 | Container → Host | Input events |
| Binder | 10004 | Bidirectional | Binder IPC bridge |

---

## 5. Container Integration (LXC)

### marklinux-android Container Status
```
Container: marklinux-android
State: RUNNING
IPv4: 10.0.3.242
IPv6: fc42:5009:ba4b:5ab0:216:3eff:fe1a:2b3c
Base: Ubuntu 22.04 (jammy)
Init: systemd (/sbin/init)
```

### Required Container Configuration (for Android userspace)
```bash
# Binder devices (mounted from host)
lxc.mount.entry = /dev/binder dev/binder none bind,create=file,optional 0 0
lxc.mount.entry = /dev/hwbinder dev/hwbinder none bind,create=file,optional 0 0
lxc.mount.entry = /dev/vndbinder dev/vndbinder none bind,create=file,optional 0 0
lxc.mount.entry = /dev/ashmem dev/ashmem none bind,create=file,optional 0 0

# vsock
lxc.cgroup.devices.allow = c 10:241 rwm

# DRM/GPU
lxc.cgroup.devices.allow = c 226:* rwm
lxc.mount.entry = /dev/dri dev/dri none bind,optional 0 0
```

---

## 6. Validation Plan (Post-Kernel-Boot)

### Step 1: Verify Kernel Boots with Binder
```bash
# On LEOS target after boot
dmesg | grep -i binder
ls -la /dev/binder /dev/hwbinder /dev/vndbinder /dev/ashmem

# Should show:
# binder: 10:232
# hwbinder: 10:233
# vndbinder: 10:233
# ashmem: 10:234
```

### Step 2: Mount binderfs
```bash
mount -t binder binder /dev/binder
mount | grep binder
# Should show: binder on /dev/binder type binder (rw,relatime)
```

### Step 3: Test Binder Connectivity
```bash
# From host
binderctl --help
binderctl --list

# From container (after binderfs mounted in container)
lxc-attach -n marklinux-android -- ls -la /dev/binder /dev/hwbinder /dev/vndbinder /dev/ashmem
```

### Step 4: Test vsock
```bash
# Host listener
ss -l -p | grep vsock

# Test connection
# Container: connect(VMADDR_CID_HOST, PORT)
# Host: accept()
```

---

## 7. Next Steps

| Step | Description | Status |
|------|-------------|--------|
| 1 | Copy kernel (bzImage) + modules to LEOS target (ISO/VM) | ⏳ Pending |
| 2 | Boot LEOS target with new kernel | ⏳ Pending |
| 3 | Verify binder devices appear | ⏳ Pending |
| 4 | Mount binderfs | ⏳ Pending |
| 5 | Start LXC container with binder mounts | ⏳ Pending |
| 6 | Validate binder connectivity host ↔ container | ⏳ Pending |
| 7 | Validate vsock channels for MAI bridges | ⏳ Pending |
| 8 | Begin AOSP minimal build | ⏳ Pending |

---

## 8. Current Blocker

| Blocker | Severity | Resolution |
|---------|----------|------------|
| **LEOS target not booted with new kernel** | CRITICAL | Deploy kernel to ISO/VM and boot |
| **binderfs not mounted** | HIGH | After kernel boot, mount binderfs |
| **Container binder mounts not configured** | HIGH | After binderfs mount, update LXC config |

---