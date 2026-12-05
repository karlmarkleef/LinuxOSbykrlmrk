# MAI M3.8 Phase 0 — Android Environment Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This audit investigates the actual Android/Linux execution environment to determine whether a real Android acquisition agent can be built, compiled, and executed. It covers:

- Android container presence (Waydroid, LXC, adb, systemd-nspawn)
- Android userspace (rootfs, init, SurfaceFlinger, gralloc, HWC)
- Kernel support (binder, ashmem, ion, DRM, user namespaces)
- Android NDK and cross-compilation toolchain
- Graphics devices (DRM render nodes, NVIDIA, uinput)
- Wayland/compositor environment
- SELinux and user namespace configuration
- UID/GID mapping across potential container boundaries

## 2. Environment Facts

| Fact | Value | Source |
|------|-------|--------|
| Host kernel | Linux 6.18.54.1-microsoft-standard-WSL2 | `uname -a` |
| Host architecture | x86_64 | `uname -m` |
| Current user | root (uid=0, gid=0) | `id` |
| User namespaces | max_user_namespaces=64397, `unshare -U` OK | `/proc/sys/user/max_user_namespaces` |
| SELinux | Not compiled (`-SELINUX`), no `getenforce`/`sestatus` | systemd 262 build flags |
| systemd-nspawn | Available (systemd 262) | `systemd-nspawn --version` |
| machinectl | Available | `machinectl --version` |
| Waydroid | Package `extra/waydroid 1.6.3-1` exists in repo | `pacman -Ss waydroid` |
| Waydroid install | **FAILED** — `pipewire-session-manager` and `pulse-native-provider` return HTTP 404 on mirror | `pacman -S waydroid` |
| Waydroid kernel deps | `binder_linux` and `ashmem_linux` modules NOT available; `modprobe` fails; no kernel headers to build out-of-tree | `lsmod`, `modprobe` |
| Android container | **NONE** — no waydroid, no lxc, no adb, no `/system`, `/vendor`, `/data` | `which`, `ls` |
| adb | Not installed | `which adb` |
| lxc | Not installed | `which lxc lxc-attach lxc-ls` |
| Android NDK | r27c (27.2.12479018) at `/home/workspace/tools/android-ndk-r27c` | `source.properties` |
| NDK clang | clang 18.0.3 | `clang --version` |
| NDK sysroot APIs | `hardware_buffer.h` (AHardwareBuffer_*), `NdkImage.h`, `NdkImageReader.h` present | sysroot listing |
| Rust targets | `aarch64-linux-android`, `arm-linux-androideabi`, `armv7-linux-androideabi`, `i686-linux-android`, `riscv64-linux-android`, `x86_64-linux-android` | `rustc --print target-list` |
| Wayland display | `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir` (WSLg) | environment |
| Wayland socket | `/mnt/wslg/runtime-dir/wayland-0` exists (owned by `builder`) | `ls -la` |
| Compositor | No Hyprland, no weston locally | `which` |
| DRM devices | `/dev/dri/card0`, `/dev/dri/renderD128` exist | `ls -la /dev/dri` |
| NVIDIA devices | None (`/dev/nvidia*` absent) | `ls` |
| uinput | `/dev/uinput` absent | `ls` |
| Build tools | `gcc`, `g++`, `make`, `pkg-config`, `pacman` available; no `cmake`, no `ninja` | `which` |
| Vulkan headers | Absent | `ls /usr/include/vulkan` |
| GLES headers | Absent (EGL only) | `ls /usr/include/GLES` |
| Network | Available (NDK r27c download returned HTTP 200) | `curl -sI` |

## 3. Key Findings

### 3.1 No Android container exists

There is no Waydroid, LXC, adb, or any other Android container. The paths `/system`, `/vendor`, and `/data` do not exist. There is no Android rootfs, no init, no SurfaceFlinger, no gralloc HAL, and no Hardware Composer HAL available in the environment.

Waydroid is available in the Arch package repository (`extra/waydroid 1.6.3-1`), but installation fails because two dependency packages (`pipewire-session-manager`, `pulse-native-provider`) return HTTP 404 on the configured mirror (`geo.mirror.pkgbuild.com`). Even if installation succeeded, waydroid requires the `binder_linux` and `ashmem_linux` kernel modules, which are **not** present in the WSL2 kernel and cannot be built out-of-tree because no kernel headers are installed.

### 3.2 Kernel lacks Android IPC modules

```
modprobe binder_linux   -> FATAL: Module binder_linux not found
modprobe ashmem_linux   -> FATAL: Module ashmem_linux not found
```

Waydroid and most Android-container solutions depend on `binder` for IPC between Android userspace components and `ashmem` (or `ion`) for shared memory. Without these modules, no Android userspace (SurfaceFlinger, gralloc, etc.) can function. The WSL2 kernel is Microsoft's distribution and does not include these staging drivers, and there are no kernel headers available to compile them.

### 3.3 NDK r27c is available for cross-compilation

The NDK is fully extracted at `/home/workspace/tools/android-ndk-r27c` with:
- `clang-18` (Android clang 18.0.3 based on LLVM r522817c)
- Sysroot headers: `android/hardware_buffer.h`, `media/NdkImage.h`, `media/NdkImageReader.h`
- Rust android targets are installed

This means the Android agent **can be cross-compiled** from the Linux host, but it cannot be executed locally because there is no Android runtime to run it on.

### 3.4 No compositor available for DMA-BUF testing

WSLg provides a Wayland display (`wayland-0`), but no Hyprland or weston binary is installed locally. The WSLg compositor runs on the Windows side and was previously probed: it does not advertise `zwp_linux_dmabuf_v1`.

## 4. Acquirable Graphics Components (None Present)

| Component | Status |
|-----------|--------|
| Android rootfs (`/system`, `/vendor`) | Absent |
| SurfaceFlinger | Absent |
| gralloc HAL | Absent |
| Hardware Composer HAL | Absent |
| Binder driver | Absent (kernel module missing) |
| Ashmem/Ion driver | Absent (kernel module missing) |
| adb | Not installed |
| Waydroid | Install fails (missing packages + missing kernel modules) |

## 5. Graphics Devices Available for Host-Side Testing

| Device | Path | Notes |
|--------|------|-------|
| DRM card | `/dev/dri/card0` | Present |
| DRM render node | `/dev/dri/renderD128` | Present |
| NVIDIA | None | No `/dev/nvidia*` |
| uinput | None | `/dev/uinput` absent |

## 6. UID/GID and Credential Considerations

- The host runs as root (uid=0, gid=0).
- If an Android container were available (e.g., via waydroid), Android apps run under a dedicated `u0_a*` UID range (typically `10000+`) inside the container's user namespace.
- `SO_PEERCRED` returns credentials as seen by the host kernel. Across a user namespace boundary, the mapped UID may differ from the container-internal UID.
- The listener must be configured with the **host-mapped** UID of the agent process, not the container-internal UID.
- No user namespace mapping is currently configured because no container exists.

## 7. Feasibility Assessment

| Task | Feasible Without Container? | Requires Container? |
|------|----------------------------|---------------------|
| Cross-compile Android agent (C++/NDK) | Yes | No |
| Write agent source using NDK APIs | Yes | No |
| Execute agent on real Android | No | Yes |
| Acquire real app buffers (SurfaceFlinger/gralloc) | No | Yes |
| Transfer real DMA-BUF fd via SCM_RIGHTS | No | Yes |
| Live cross-container integration test | No | Yes |
| Host listener unit tests (synthetic fds) | Yes | No |
| Host-side Rust regression tests | Yes | No |

## 8. Files Changed / Created

- `android/MAI_M3_8_PHASE_0_ANDROID_AUDIT.md` — this document

No source code changes in this phase.

## 9. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | No waydroid, lxc, adb, `/system`, `/vendor` | Agent cannot execute; real app buffers unavailable |
| Missing binder/ashmem kernel modules | `modprobe` fails; no kernel headers | Waydroid cannot run even if packages install |
| Partial waydroid package install | `pipewire-session-manager`, `pulse-native-provider` HTTP 404 | Waydroid packages cannot be fully installed |
| No Hyprland/weston locally | `which` returns nothing | Live compositor DMA-BUF import cannot be tested |
| No `/dev/uinput` | Path absent | Input injection unavailable |

## 10. Next Steps

1. Write Phase 1 graphics stack research documenting AHardwareBuffer/GraphicBuffer/BufferQueue/SurfaceFlinger acquisition approaches.
2. Design the acquisition architecture (Phase 2), selecting the most feasible approach given no container is available.
3. Implement the Android agent source (Phase 3) using NDK r27c, cross-compilable from the host.
4. Prepare host listener integration (Phase 4) — already implemented in M3.7 (`android_listener.rs`).
5. Cross-compile the agent with NDK clang where possible; mark execution-dependent phases as BLOCKED BY ENVIRONMENT.
