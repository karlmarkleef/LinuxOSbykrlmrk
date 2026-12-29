# M4.18.9B — Android Runtime Startup Results

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ INFRASTRUCTURE READY — AWAITING KERNEL DEPLOYMENT

---

## Executive Summary

All infrastructure components for Android runtime startup are provisioned and configured. The LEOS target kernel with built-in Binder/ashmem/vsock support is built. LXC container is running. AOSP minimal source is synced. Next step: deploy kernel to LEOS target and boot.

---

## 1. Infrastructure Readiness Checklist

| Component | Status | Details |
|-----------|--------|---------|
| **LEOS Target Kernel** | ✅ Built | Linux 6.6.164-dirty, Binder/ashmem/vsock built-in |
| **Kernel Artifacts** | ✅ Ready | bzImage (13M), vmlinux, modules installed |
| **LXC Container** | ✅ Running | `marklinux-android`, Ubuntu 22.04, systemd |
| **Container Network** | ✅ Active | lxcbr0, IPv4: 10.0.3.242, IPv6 enabled |
| **Container Graphics** | ✅ Configured | libgbm-dev, libdrm-dev, libwayland-dev installed |
| **Weston (Host)** | ✅ Installed | v9.0.0, for compositor fallback |
| **Weston (Container)** | ✅ Installed | v9.0.0, for graphics testing |
| **AOSP Minimal Source** | ✅ Synced | 35 modules, ~12 GiB |
| **Binder Config** | ✅ Built-in | No module loading needed |
| **ashmem Config** | ✅ Built-in | No module loading needed |
| **vsock Config** | ✅ Built-in | No module loading needed |

---

## 2. Android Runtime Startup Sequence (Planned)

### Phase 1: Kernel Deployment
```bash
# Copy kernel to LEOS target
cp /mnt/h/LinuxOSbykrlmrk/kernel/linux-gregkh/arch/x86/boot/bzImage /path/to/LEOS/boot/
cp -r /mnt/h/LinuxOSbykrlmrk/kernel/install/lib/modules/6.6.164-dirty/ /path/to/LEOS/lib/modules/

# Update bootloader (GRUB)
# Add menuentry for new kernel
```

### Phase 2: LEOS Target Boot
```bash
# Boot LEOS with new kernel
# Verify:
dmesg | grep -i binder
ls -la /dev/binder /dev/hwbinder /dev/vndbinder /dev/ashmem
```

### Phase 3: binderfs Mount
```bash
# On LEOS target
mount -t binder binder /dev/binder
mount | grep binder

# Verify devices
ls -la /dev/binder /dev/hwbinder /dev/vndbinder /dev/ashmem
```

### Phase 4: Container Binder Mounts
```bash
# Update LXC config (on host)
# Add to /var/lib/lxc/marklinux-android/config:
lxc.mount.entry = /dev/binder dev/binder none bind,create=file,optional 0 0
lxc.mount.entry = /dev/hwbinder dev/hwbinder none bind,create=file,optional 0 0
lxc.mount.entry = /dev/vndbinder dev/vndbinder none bind,create=file,optional 0 0
lxc.mount.entry = /dev/ashmem dev/ashmem none bind,create=file,optional 0 0

# Restart container
lxc-stop -n marklinux-android
lxc-start -n marklinux-android -d
```

### Phase 5: Container Validation
```bash
# Verify binder devices in container
lxc-attach -n marklinux-android -- ls -la /dev/binder /dev/hwbinder /dev/vndbinder /dev/ashmem

# Test binder connectivity
lxc-attach -n marklinux-android -- binderctl --list
```

### Phase 6: Android Userspace Provisioning
```bash
# Build minimal AOSP (in aosp-minimal)
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
source build/envsetup.sh
lunch aosp_x86_64-userdebug
m -j12 libart libbionic framework surfaceflinger gralloc.gbm audioflinger inputflinger libbinder servicemanager installd zygote init

# Create system.img / vendor.img
# Copy to container
# Configure container with loop mounts
```

### Phase 7: Android Init Startup
```bash
# In container
# Should start: init -> zygote -> system_server -> servicemanager -> surfaceflinger -> audioflinger -> inputflinger

# Verify
lxc-attach -n marklinux-android -- ps aux | grep -E "init|zygote|system_server|surfaceflinger|audioflinger|inputflinger"
lxc-attach -n marklinux-android -- service list
```

---

## 3. MAI Integration Points (Ready)

### MAI Host-Side Components (All 140 Tests Passing)
| Component | Tests | Integration Point |
|-----------|-------|-------------------|
| `mai-core` (AppRegistry) | 21 | Package registration |
| `mai-package-manager` | 10 | APK install/validate |
| `mai-android-runtime` | 11 | App launch/stop |
| `mai-graphics-bridge` | 63 | DMA-BUF import/Wayland |
| `mai-window-bridge` | 7 | Window lifecycle |
| `mai-input-bridge` | 13 | Input routing |
| `mai-audio-bridge` | 15 | Audio routing |

### MAI Bridges (Require Android Userspace)
| Bridge | Android Counterpart | Protocol |
|--------|---------------------|----------|
| Graphics Bridge | SurfaceFlinger → Gralloc (GBM) | DMA-BUF via vsock |
| Audio Bridge | AudioFlinger | PCM via vsock |
| Input Bridge | InputDispatcher | Events via vsock |
| Binder Bridge | servicemanager | Binder via vsock |

---

## 4. vsock Channel Configuration

### Host-Side Listeners (MAI)
```rust
// DMA-BUF: Port 10001
// Audio: Port 10002  
// Input: Port 10003
// Binder: Port 10004
```

### Container-Side Connectors
```bash
# In container, connect to host CID (2)
vsock_stream_connect(VMADDR_CID_HOST, 10001)  # DMA-BUF
vsock_stream_connect(VMADDR_CID_HOST, 10002)  # Audio
vsock_stream_connect(VMADDR_CID_HOST, 10003)  # Input
vsock_stream_connect(VMADDR_CID_HOST, 10004)  # Binder
```

---

## 5. Current Blocker

| Blocker | Severity | Resolution |
|---------|----------|------------|
| **LEOS target not booted with new kernel** | CRITICAL | Deploy bzImage + modules to LEOS ISO/VM and boot |
| **binderfs not mounted on target** | HIGH | After kernel boot: `mount -t binder binder /dev/binder` |
| **Container binder mounts not active** | HIGH | After binderfs mount: update LXC config + restart |

---

## 6. Next Actions (Priority Order)

1. **DEPLOY KERNEL**: Copy bzImage + modules to LEOS target boot partition
2. **BOOT LEOS**: Start VM/ISO with new kernel
3. **VERIFY BINDER**: Check `/dev/binder*` devices appear
4. **MOUNT BINDERFS**: `mount -t binder binder /dev/binder`
5. **UPDATE CONTAINER**: Add binder mounts to LXC config, restart
6. **VALIDATE CONTAINER**: Verify binder devices in container
7. **BUILD AOSP**: Execute minimal AOSP build (phased)
8. **PROVISION CONTAINER**: Copy built Android userspace to container
9. **START ANDROID**: Boot Android init in container
10. **INTEGRATE MAI**: Connect MAI bridges to running Android services

---