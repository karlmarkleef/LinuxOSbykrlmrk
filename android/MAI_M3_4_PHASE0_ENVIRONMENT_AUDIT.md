# MAI M3.4 — Phase 0: Repository and Environment Audit

**Date:** 2026-11-19  
M**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 0 — Repository and Environment Audit  
**Component:** MAI workspace (`android/`)  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild) — x86_64

---

## 1. Repository Inspection

### 1.1 Workspace

- Root manifest: `android/Cargo.toml`
- Members: `mai-core`, `mai-window-bridge`, `mai-input-bridge`, `mai-graphics-bridge`,
  `mai-clipboard-bridge`, `mai-notification-bridge`, `mai-audio-bridge`,
  `mai-android-runtime`, `mai-package-manager`, `mai-security-manager`,
  `mai-android-platform`, `apk-installer`
- Graphics-relevant workspace dependencies:
  - `wayland-client = "0.30"`, `wayland-protocols = "0.30"` (features: `unstable`, `client`),
    `wayland-backend = "0.3"`, `smithay-client-toolkit = "0.15"`
  - `gbm = "0.11"`, `drm = "0.1"`, `drm-fourcc = "2"`, `egl = { package = "khronos-egl" }`, `ash = "0.37"`

### 1.2 Key M3.3 artifacts inspected

| Area | File | Note |
|------|------|------|
| Bridge surface lifecycle | `mai-graphics-bridge/src/lib.rs` | `create_wayland_surface_for_app`, `destroy_wayland_surface_for_app`, `attach_buffer_to_surface`, `set_surface_damage`, `submit_frame`, `stop`, `destroy_all_wayland_surfaces`, `wayland_surface_count` (fixed) |
| Wayland surface | `mai-graphics-bridge/src/wayland_surface.rs` | `WaylandSurface::new_dmabuf`, `new_drm`, `attach_buffer`, `set_damage`, `android_surface_to_buffer_handle`, `is_valid_drm_format` |
| Android surface | `mai-graphics-bridge/src/android_surface.rs` | DMA-BUF fd + RAII close on Drop, `to_buffer_handle`, `to_buffer_config` |
| Buffer sync | `mai-graphics-bridge/src/buffer_sync.rs` | `SyncFd`, `SyncObj`, `FenceValue` |
| Capabilities | `mai-graphics-bridge/src/graphics_capabilities.rs` | DRM ioctl queries, GBM formats, DMABUF caps, Wayland caps placeholders |
| Backend | `mai-graphics-bridge/src/backend.rs` | `DrmGbmBackend`, `DrmDeviceHandle`, `GbmDeviceHandle`, `DrmCapabilities`, `validate_dmabuf_params` |
| Runtime graphics | `mai-android-runtime/src/lib.rs` | `graphics_enabled`, real monotonic surface ID reservation, launch/stop wiring |

### 1.3 Git state

- Repository root: `/mnt/h/LinuxOSbykrlmrk`, branch `main`.
- `git status --porcelain` could not be completed within a 10-minute window (observed slowness/hang); treat the working tree as having uncommitted MAI source changes (consistent with prior sessions). No destructive git operation was performed.

---

## 2. Environment Capability Classification

| # | Capability | Classification | Evidence | Notes |
|---|------------|----------------|----------|-------|
| 1 | OS / kernel | AVAILABLE | `Linux ... 6.18.54.1-microsoft-standard-WSL2 #1 SMP PREEMPT_DYNAMIC ... x86_64 GNU/Linux`; `/proc/version` | WSL2 kernel (Microsoft standard-WSL2). |
| 2 | Rust toolchain | AVAILABLE | Rust 1.99.1 (prior sessions) | Build toolchain present. |
| 3 | GPU device (NVIDIA RTX 2060) | AVAILABLE (virtualized) | `nvidia-smi` OK; GPU 0 = `NVIDIA GeForce RTX 2060 ...`, BusId `00000000:08:00.0`, VRAM 8192 MiB (8 GB), ~2776 MiB used; KMD 621.14 / UMD 13.5; `/dev/dri/card0`, `/dev/dri/renderD128`, `/dev/dxg` present | NVIDIA driver stack present but running under WSL2 virtualization. |
| 4 | DRM render node | AVAILABLE | `/dev/dri/renderD128` (`crw------- root root`, major 226 minor 128) | GBM/DMA-BUF path can be compiled against. |
| 5 | Wayland display socket | PARTIALLY AVAILABLE | `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir`; socket file `/mnt/wslg/runtime-dir/wayland-0` + `.lock` exist; connection attempt → `No such device or address` (no listener) | Socket infrastructure present; no compositor listening. |
| 6 | Wayland compositor (Hyprland) | UNAVAILABLE | `which hyprland` → not found; `which hyprctl` → not found; no Hyprland process running; no `/run/user/<UID>/hypr/` socket dir | Cannot create `wl_surface`, cannot bind `zwp_linux_dmabuf_v1`. |
| 7 | Wayland linux-dmabuf protocol | NOT VERIFIED | Dependent on compositor availability (blocker) | No runtime enumeration possible in WSL2. |
| 8 | EGL / GBM functional path | PARTIALLY AVAILABLE | `/dev/dri` present; GBM crate + libdrm present; no compositor; no real scanout pipeline | Cannot validate presentation. |
| 9 | Android runtime (Waydroid / LXC) | UNAVAILABLE | `which waydroid/lxc/lxc-attach/adb/am` → not found; no container runtime | Cannot obtain real Android DMA-BUF fds. |
| 10 | PipeWire daemon | UNAVAILABLE | `pgrep pipewire` → no process; binary `/usr/sbin/pipewire` + `pw-cli` present; no `/dev/snd` | Audio bridge not runtime-validatable here. |
| 11 | `/dev/snd` (ALSA) | UNAVAILABLE | `ls /dev/snd` → no such file | Audio backend cannot be runtime-validated here. |
| 12 | `/dev/uinput` | UNAVAILABLE | absent | Input bridge cannot be runtime-validated here. |
| 13 | Native Linux hardware | UNAVAILABLE | All testing occurs in WSL2 | Target hardware (Ryzen 5 5600X, 24 GB RAM, RTX 2060 Super, 8 GB VRAM, native Linux) not present in this environment. |

### 1.4 Process / service state

- No running Hyprland/Weston/Xorg compositor process.
- No running PipeWire daemon.
- No running Wayland client compositor.

### 1.5 Environment summary

- **Overall execution environment:** WSL2 (Linux subsystem on Windows 11), NOT native Linux, NOT bare-metal.
- **GPU:** virtualized NVIDIA (RTX 2060 Super) — driver + DRM nodes exist, but real scanout/DMA-BUF presentation path cannot be validated here.
- **Wayland:** socket exists but compositor absent → presentation path cannot be exercised.
- **Android:** no container runtime → buffer acquisition cannot be exercised.
- **Audio/input:** unavailable as before.

---

## 2. Phase 0 Conclusion

Phase 0 audit complete.

- Repository: M3.3 implementation present and verified at build/test level.
- Environment: WSL2 with virtualized NVIDIA GPU, Wayland socket without compositor, no Android container, no PipeWire, no uinput.

**Hardware validation for M3.4 Phase 6 is definitively blocked in this environment. All remaining M3.4 work must be preparation, implementation, and software verification only.**

---

## 3. Next Phase

Proceed to **Phase 1 — Technical Feasibility Analysis** (`MAI_M3_4_PHASE1_FEASIBILITY_REPORT.md`).
