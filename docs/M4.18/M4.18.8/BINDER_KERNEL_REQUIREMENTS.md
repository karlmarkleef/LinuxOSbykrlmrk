# M4.18.8 — Binder Target Kernel Requirements

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ REQUIREMENTS DOCUMENTED

---

## Executive Summary

This document specifies the exact kernel configuration requirements for Android Binder IPC support on the LEOS target kernel. The current WSL2 build-host kernel lacks Binder support entirely.

---

## Current Environment Analysis

### WSL2 Build-Host Kernel (Current)
```
Kernel: 6.18.54.1-microsoft-standard-WSL2
Binder Support: ❌ NOT PRESENT
```

```bash
# Verification
ls -la /dev/binder /dev/hwbinder /dev/vndbinder
# ls: cannot access '/dev/binder': No such file or directory

grep -i binder /boot/config-$(uname -r)
# No output - Binder not configured
```

**Conclusion:** WSL2 kernel lacks Android Binder support entirely. This is expected - WSL2 uses Microsoft's kernel which doesn't include Android Binder drivers.

---

## LEOS Target Kernel Requirements

### Required Kernel Configuration

| Config Option | Required Value | Purpose |
|---------------|----------------|---------|
| `CONFIG_ANDROID_BINDER_IPC` | `y` | Main Binder IPC driver |
| `CONFIG_ANDROID_BINDERFS` | `y` | Binder filesystem (binderfs) |
| `CONFIG_ANDROID_BINDER_IPC_SELFTEST` | `n` | Disable selftests (production) |
| `CONFIG_ASHMEM` | `y` | Android shared memory |

### Kernel Version Requirements
- **Minimum:** Linux 5.10 (Binder mainlined in 5.10)
- **Recommended:** Linux 6.1+ (LTS, better Binder stability)
- **LEOS Target:** Linux 6.6+ or 6.12 LTS

---

## Binder Device Requirements

### Required Device Nodes
| Device | Major:Minor | Purpose | Permissions |
|--------|-------------|---------|-------------|
| `/dev/binder` | 10:232 | Main Binder IPC | `crw-rw-rw-` root:system |
| `/dev/hwbinder` | 10:233 | HIDL Binder | `crw-rw-rw-` root:system |
| `/dev/vndbinder` | 10:233 | Vendor Binder | `crw-rw-rw-` root:vendor |

### binderfs Filesystem
```
# Mount binderfs (typically in initramfs or early boot)
mount -t binder binder /dev/binder

# Or via /etc/fstab
binder  /dev/binder  binder  defaults  0  0
```

### Kernel Module Dependencies
```
binder_linux (CONFIG_ANDROID_BINDER_IPC=y)
binderfs   (CONFIG_ANDROID_BINDERFS=y)
ashmem     (CONFIG_ASHMEM=y)
```

---

## Binder IPC Architecture

### Communication Flow
```
Android App (Container)          Host (LEOS)           LEOS Services
    │                               │                       │
    ├── Binder IPC ────────────────▶│                       │
    │                               │                       │
    ├── /dev/binder                 │                       │
    │   (binderfs mount)            │                       │
    │                               │                       │
    │                               ├── Binder Bridge ────▶ MAI Services
    │                               │   (vsock proxy)       │
    │                               │                       │
    │                               ├── MAI Graphics Bridge
    │                               ├── MAI Audio Bridge
    │                               ├── MAI Input Bridge
    │                               └── MAI Window Bridge
```

### binderfs Mount in Container
```bash
# Container config (/var/lib/lxc/marklinux-android/config)
lxc.mount.entry = /dev/binder dev/binder none bind,create=file 0 0
lxc.mount.entry = /dev/hwbinder dev/hwbinder none bind,create=file 0 0
lxc.mount.entry = /dev/vndbinder dev/vndbinder none bind,create=file 0 0

# OR mount inside container init
mount -t binder binder /dev/binder
```

### Binder IPC over vsock (Alternative)
```rust
// Host side - binder vsock listener
let listener = VsockListener::bind(&SockAddr::new(VMADDR_CID_HOST, BINDER_PORT))?;

loop {
    let (stream, _) = listener.accept().await?;
    tokio::spawn(async move {
        // Forward binder transactions over vsock
        forward_binder_over_vsock(stream).await;
    });
}

// Container side - connect to host
let stream = VsockStream::connect(&SockAddr::new(VMADDR_CID_HOST, BINDER_PORT)).await?;
```

---

## Binder IPC Namespaces & Security

### Namespace Isolation
| Namespace | Binder Behavior |
|-----------|-----------------|
| **PID** | Separate |
| **Network** | Separate |
| **Mount** | Separate |
| **IPC (SysV)** | Separate |
| **UTS** | Separate |
| **User** | Mapped (UID/GID offset) |
| **Cgroup** | Separate |
| **Binder** | **Shared via binderfs mount** |

### Security Model
| Threat | Mitigation |
|--------|------------|
| Container → Host Binder calls | SELinux/AppArmor on host |
| Container → Container calls | Binder namespace isolation (future) |
| Malicious binder transactions | SELinux policy on host |
| Binder DoS | cgroups v2 limits on binder threads |

### SELinux Policy (Host)
```te
# /etc/selinux/targeted/modules/active/modules/mai.pp
module mai 1.0;

require {
    type unconfined_t;
    type binder_device_t;
    class binder { transfer call set_context_mgr };
}

allow unconfined_t binder_device_t:binder { transfer call set_context_mgr };
```

---

## Kernel Build Requirements

### Minimal .config for LEOS Target
```bash
# Android Binder
CONFIG_ANDROID_BINDER_IPC=y
CONFIG_ANDROID_BINDERFS=y
CONFIG_ANDROID_BINDER_IPC_SELFTEST=n

# Android Shared Memory
CONFIG_ASHMEM=y

# Required for binderfs
CONFIG_FS_BINDER=y

# Required for vsock (virtio)
CONFIG_VIRTIO_VSOCKETS=y
CONFIG_VIRTIO_VSOCKETS_COMMON=y
CONFIG_HYPERV_VSOCKETS=n  # Not Hyper-V
```

### Kernel Version
- **Minimum:** Linux 5.10 (Binder mainlined in 5.10)
- **Recommended:** Linux 6.6 LTS or 6.12 LTS
- **LEOS Target:** Linux 6.6+ or 6.12 LTS

---

## Container Binder Access

### LXC Configuration
```bash
# /var/lib/lxc/marklinux-android/config

# Binder devices
lxc.mount.entry = /dev/binder dev/binder none bind,create=file 0 0
lxc.mount.entry = /dev/hwbinder dev/hwbinder none bind,create=file 0 0
lxc.mount.entry = /dev/vndbinder dev/vndbinder none bind,create=file 0 0

# Capabilities
lxc.cap.drop = mac_admin mac_override sys_time sys_module sys_rawio
lxc.cap.keep = CAP_SYS_ADMIN CAP_SYS_RESOURCE CAP_DAC_OVERRIDE CAP_SYS_RAWIO

# Devices
lxc.cgroup.devices.allow = c 512:* rwm   # binder
lxc.cgroup.devices.allow = c 10:232 rwm  # hwbinder
lxc.cgroup.devices.allow = c 10:233 rwm  # vndbinder
lxc.cgroup.devices.allow = c 10:241 rwm  # vsock
```

### Container init
```bash
# /var/lib/lxc/marklinux-android/rootfs/etc/init.d/00-binder
#!/bin/sh
mount -t binder binder /dev/binder
mount -t binder binder /dev/hwbinder
mount -t binder binder /dev/vndbinder
```

---

## Verification Checklist

| Check | Command | Expected |
|-------|---------|----------|
| Kernel config | `grep ANDROID_BINDER /boot/config-$(uname -r)` | `=y` |
| Binder module | `lsmod | grep binder` | `binder_linux` |
| Device nodes | `ls -la /dev/binder /dev/hwbinder /dev/vndbinder` | `crw-rw-rw-` |
| binderfs mount | `mount | grep binder` | `binder on /dev/binder` |
| Binder test | `binderctl --help` | Success |

---

## WSL2 vs LEOS Target Distinction

### WSL2 Build-Host Kernel (Current)
```
Kernel: 6.18.54.1-microsoft-standard-WSL2
Binder: ❌ NOT SUPPORTED
Reason: Microsoft WSL2 kernel lacks Android Binder
```

### LEOS Target Kernel (Required)
```
Kernel: 6.6.x or 6.12.x (custom build)
Binder: ✅ CONFIG_ANDROID_BINDER_IPC=y
Binderfs: ✅ CONFIG_ANDROID_BINDERFS=y
Ashmem: ✅ CONFIG_ASHMEM=y
```

**Key Distinction:** WSL2 kernel is Microsoft's kernel for WSL2. LEOS target kernel is a separate custom build for the LEOS deployment target. They are completely separate.

---

## Risk Assessment

| Risk | Impact | Mitigation |
|-------|--------|------------|
| WSL2 kernel lacks Binder | Blocks WSL2 testing | Use separate LEOS target VM |
| Kernel build complexity | Delays deployment | Document build process |
| Binderfs SELinux | Policy conflicts | Pre-built SELinux module |
| Kernel version mismatch | ABI breakage | Pin to 6.6 LTS |
| Vendor kernel patches | Proprietary drivers | Use mainline + patches |

---

## Conclusion

**Binder support is a hard requirement** for Android runtime on LEOS. The target kernel **must** be built with:
- `CONFIG_ANDROID_BINDER_IPC=y`
- `CONFIG_ANDROID_BINDERFS=y`
- `CONFIG_ASHMEM=y`

This requires a **custom kernel build** for the LEOS target. The WSL2 build-host kernel cannot be used for Android runtime testing.

**Status:** Requirements documented. Implementation pending kernel build milestone (M4.18.9+).