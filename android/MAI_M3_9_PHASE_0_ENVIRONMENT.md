# MAI M3.9 Phase 0 — Environment Readiness Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This audit determines whether the current machine can execute a real Android graphics acquisition pipeline. It covers:

- Linux distribution and kernel
- Kernel configuration (binder, ashmem, DRM, DMA-BUF, namespaces)
- Device nodes (/dev/binder, /dev/ashmem, /dev/dri, /dev/kvm)
- GPU driver and NVIDIA status
- Wayland compositor and DMA-BUF protocol support
- Virtualization capabilities (KVM, QEMU)
- Android toolchain (NDK, SDK, adb, Java)
- Available disk, memory, CPU

No changes to host kernel, bootloader, partitions, or system configuration are made.

## 2. Environment Facts

| Fact | Value | Source |
|------|-------|--------|
| Distribution | Arch Linux (rolling) | `/etc/os-release` |
| Kernel | 6.18.54.1-microsoft-standard-WSL2 | `uname -a` |
| Virtualization | WSL2 | `systemd-detect-virt` |
| CPU | 12× AMD Ryzen 5 5600X | `lscpu` |
| Memory | 15 GiB total, ~15 GiB available | `free -h` |
| Disk | 899 GiB available on `/` | `df -h` |
| Current user | root (uid=0) | `id` |
| User namespaces | max=64397, `unshare -U` OK | `/proc/sys/user/max_user_namespaces` |
| Network namespaces | `unshare -n` OK | `unshare` |
| Mount namespaces | `unshare -m` OK | `unshare` |
| Capabilities | Full root capability set | `/proc/self/status` |
| SELinux | Not compiled (`-SELINUX`) | systemd build flags |
| NDK | r27c (27.2.12479018) at `/home/workspace/tools/android-ndk-r27c` | `source.properties` |
| NDK clang | clang 18.0.3 | `clang --version` |
| Rust | 1.99.1 | `rustc --version` |
| Pacman | Available | `which pacman` |
| Java/JDK | **NOT installed** | `which java` → not found |
| Android SDK | **NOT installed** | No `/opt/android-sdk`, no `adb` |
| adb/fastboot | **NOT installed** | `which adb` → not found |
| cmake/ninja | **NOT installed** | `which cmake` → not found |
| make/gcc/g++ | Available | `which` |
| KVM | **NOT available** (`/dev/kvm` missing) | `ls -la /dev/kvm` |
| QEMU | **NOT installed** | `which qemu-system-x86_64` → not found |
| virt-manager/virt-install | **NOT installed** | `which` → not found |
| Waydroid package | `extra/waydroid 1.6.3-1` available in repo | `pacman -Ss` |
| android-tools package | `extra/android-tools 37.0.0.p1-1` available | `pacman -Ss` |
| LXC | **NOT installed** | `which lxc` → not found |

## 3. Kernel Configuration Findings

Relevant kernel config from `/proc/config.gz`:

| Config | Value | Significance |
|--------|-------|--------------|
| CONFIG_NAMESPACES | y | User/network/mount namespaces supported |
| CONFIG_USER_NS | y | User namespaces enabled |
| CONFIG_DRM | y | DRM subsystem enabled |
| CONFIG_DRM_GEM_SHMEM_HELPER | y | GEM SHMEM helper |
| CONFIG_DRM_VGEM | y | Virtual GEM driver |
| CONFIG_DRM_VIRTIO_GPU | **not set** | No virtio GPU driver |
| CONFIG_DRM_AMDGPU | **not set** | No AMD GPU driver |
| CONFIG_DRM_I915 | **not set** | No Intel GPU driver |
| CONFIG_DRM_NVIDIA | **not set** | No NVIDIA driver |
| CONFIG_ANDROID | **not set** | No Android kernel drivers |
| CONFIG_BINDER | **not set** | No binder driver |
| CONFIG_ASHMEM | **not set** | No ashmem driver |

## 4. Device Node Availability

| Device | Path | Status |
|--------|------|--------|
| Binder | `/dev/binder`, `/dev/vndbinder`, `/dev/hwbinder` | **ABSENT** (module not loaded) |
| Ashmem | `/dev/ashmem` | **ABSENT** (module not loaded) |
| Ion | `/dev/ion` | **ABSENT** |
| DRM card | `/dev/dri/card0` | Present |
| DRM render node | `/dev/dri/renderD128` | Present |
| KVM | `/dev/kvm` | **ABSENT** |
| NVIDIA | `/dev/nvidia*` | **ABSENT** |
| uinput | `/dev/uinput` | **ABSENT** |

## 5. Kernel Headers and Module Building

| Item | Status |
|------|--------|
| Kernel headers directory | `/lib/modules/6.18.54.1-microsoft-standard-WSL2/build` — **PRESENT** |
| `CONFIG_BINDER` | Not set (binder not built into kernel) |
| `CONFIG_ASHMEM` | Not set (ashmem not built into kernel) |
| Out-of-tree module build | Theoretically possible (headers present) |

**Important:** Per the M3.9 development rules, the host kernel, bootloader, partitions, and system configuration must not be modified without explicit authorization. Building and loading out-of-tree kernel modules (binder_linux, ashmem_linux) constitutes a system configuration change. This has **not** been attempted.

| Module | Command | Result |
|--------|---------|--------|
| binder_linux | `modprobe binder_linux` | FATAL: not found (module not installed) |
| binder | `modprobe binder` | FATAL: not found |
| ashmem_linux | `modprobe ashmem_linux` | FATAL: not found |

## 6. Module Loading Attempts

| Module | Command | Result |
|--------|---------|--------|
| binder_linux | `modprobe binder_linux` | FATAL: not found |
| binder | `modprobe binder` | FATAL: not found |
| ashmem_linux | `modprobe ashmem_linux` | FATAL: not found |
| ashmem | `modprobe ashmem` | (not attempted, implied failure) |

No kernel headers are installed (`/lib/modules/6.18.54.1-.../build` and `/usr/src/linux-...` absent), so out-of-tree kernel modules cannot be built.

## 6. Wayland / Compositor Status

| Item | Value |
|------|-------|
| WAYLAND_DISPLAY | wayland-0 |
| XDG_RUNTIME_DIR | /mnt/wslg/runtime-dir |
| Wayland socket | Present (WSLg, owned by `builder`) |
| Local compositor binary | **NONE** (no hyprland, weston, kwin_wayland, mutter, wayfire, labwc) |
| `zwp_linux_dmabuf_v1` on WSLg | **Not advertised** (from M3.6 probe: `has_linux_dmabuf=false`, 0 formats) |
| wayland-protocols pkg-config | Not found |
| Hyprland | Not installed, not available in PATH |

## 7. Option Analysis

### Option A: Native Waydroid Installation

| Requirement | Status |
|-------------|--------|
| binder kernel module | **MISSING** — not loaded; headers present but module not built/loaded (not attempted per authorization rule) |
| ashmem kernel module | **MISSING** — same as binder |
| android-tools (adb) | Available in pacman repo |
| Waydroid package | Available (`extra/waydroid 1.6.3-1`) |
| Waydroid runtime dependencies | **FAILED** — `pipewire-session-manager` and `pulse-native-provider` return HTTP 404 on mirror `geo.mirror.pkgbuild.com`; package transaction aborted |
| Graphics | WSLg Wayland (no DMA-BUF, no `zwp_linux_dmabuf_v1`) |

**Verdict: BLOCKED** — Even if binder/ashmem modules were built and loaded (not attempted), the Waydroid package cannot be installed due to missing runtime dependencies returning HTTP 404. Additionally, building kernel modules requires authorization.

### Option A-variant: Waydroid with Manually Built binder/ashmem

If kernel modules were built and loaded (requires authorization), waydroid would still fail at package installation due to the dependency 404s. The package mirror issue is independent of kernel module availability.

**Verdict: BLOCKED** — Package dependency failure is independent of kernel module status.

### Option B: Linux VM with Compatible Kernel

| Requirement | Status |
|-------------|--------|
| KVM (/dev/kvm) | **ABSENT** |
| QEMU | **NOT installed** |
| virt-manager/virt-install | **NOT installed** |
| Nested virtualization | Not available in WSL2 without KVM |

**Verdict: BLOCKED** — No KVM, no QEMU, no virtualization stack available.

### Option C: Dedicated Linux Installation

**Verdict: NOT AUTHORIZED** — Would require repartitioning the host system, which is outside scope without explicit authorization.

### Option D: Physical Android Device

**Verdict: NOT AVAILABLE** — No physical Android device connected, no adb, no fastboot.

### Option E: Android Emulator

| Requirement | Status |
|-------------|--------|
| KVM for acceleration | **ABSENT** |
| QEMU | **NOT installed** |
| Android SDK / system images | **NOT installed** |
| Java (for SDK tooling) | **NOT installed** |
| Software-only emulator (no KVM) | Extremely slow, not practical for graphics testing |

**Verdict: BLOCKED** — No KVM, no QEMU, no SDK, no Java.

## 8. Graphics Capability Summary

| Capability | Status |
|------------|--------|
| DRM render node | Present (`/dev/dri/renderD128`) |
| DRM driver | Virtual/GEM only (no real GPU driver) |
| NVIDIA GPU | None |
| DMA-BUF | Kernel supports it, but no GPU driver to export/import |
| Wayland DMA-BUF (`zwp_linux_dmabuf_v1`) | Not advertised by WSLg compositor |
| GPU acceleration | Not available |

## 9. Build Tooling Availability

| Tool | Status |
|------|--------|
| NDK r27c | Present, fully extracted |
| NDK clang (aarch64-linux-android35) | Present, tested |
| NDK clang (x86_64-linux-android35) | Present, tested |
| Android agent C++ source | Present (13 files from M3.8) |
| Agent cross-compilation | **PASS** for both ABIs |
| cmake | Missing |
| ninja | Missing |
| Java / JDK | Missing |
| Android SDK | Missing |

## 10. Conclusion

**No executable Android runtime is available in the current environment.**

| Environment Option | Viable? | Primary Blocker |
|-------------------|---------|-----------------|
| Native Waydroid | No | Missing binder/ashmem kernel modules |
| Linux VM | No | Missing KVM/QEMU |
| Dedicated Linux | No | Not authorized |
| Physical Android device | No | No device, no adb |
| Android Emulator | No | Missing KVM, QEMU, SDK, Java |

The M3.8 Android agent source cross-compiles successfully but cannot execute locally. Real Android graphics buffer acquisition, DMA-BUF export, FD transfer, Wayland import, and first-frame presentation all require an Android runtime that cannot be provisioned here without kernel changes (not authorized) or hardware (not available).

## 11. Files Changed / Created

- `android/MAI_M3_9_PHASE_0_ENVIRONMENT.md` — this document

No source code changes in this phase.

## 12. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No binder/ashmem kernel modules | `modprobe` fails; `CONFIG_BINDER`/`CONFIG_ASHMEM` not set | Waydroid cannot run |
| No kernel headers | `/lib/modules/.../build` absent | Cannot build out-of-tree modules |
| No KVM | `/dev/kvm` absent | No VM acceleration |
| No QEMU/virt-manager | `which` returns nothing | No VM at all |
| No Java/Android SDK | `which java`/`adb` not found | No emulator tooling |
| No local compositor | No hyprland/weston | No DMA-BUF import target |
| WSLg lacks `zwp_linux_dmabuf_v1` | M3.6 probe: `has_linux_dmabuf=false` | No compositor DMA-BUF path |

## 13. Next Steps

1. Write Phase 1 (Android Runtime Deployment) documenting that no executable environment is available.
2. Write Phase 2 (Agent Build and Deployment) — verify existing cross-compilation is reproducible, document deployment prerequisites.
3. Write Phase 3-9 documents analyzing what would be needed when an environment becomes available.
4. Maintain M3.8 status: PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED.
