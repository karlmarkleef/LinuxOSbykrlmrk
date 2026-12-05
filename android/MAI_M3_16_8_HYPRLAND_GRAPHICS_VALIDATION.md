# MAI M3.16.8 — Hyprland and Graphics Integration

**Status:** SOURCE EXISTS — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**Dependency:** Hyprland not running (see M3.16.1)

---

## 1. Hyprland Installation Status

| Package | Version | Status |
|---------|---------|--------|
| hyprland | 0.57.2-1 | Installed |
| wayland-protocols | 1.50-1 | Installed |
| mesa | 26.3.1-2 | Installed |
| vulkan-radeon | 26.3.1-2 | Installed |
| vulkan-icd-loader | 1.4.363.0-2 | Installed |
| xorg-server-xwayland | 24.1.15-1 | Installed |
| seatd | 0.9.3-1 | Installed |
| pipewire | 1.6.11-2 | Installed |
| wireplumber | 0.5.19-1 | Installed |

---

## 2. Graphics Pipeline Components

| Component | Source Code | Runtime Status |
|-----------|-------------|----------------|
| Android DMA-BUF protocol | `android_dmabuf.rs` | IMPLEMENTED |
| Host socket listener | `android_listener.rs` | IMPLEMENTED |
| DMA-BUF import (zwp_linux_dmabuf_v1) | `wayland_connection.rs`, `wayland_surface.rs` | IMPLEMENTED |
| Wayland surface lifecycle | `wayland_surface.rs` | IMPLEMENTED |
| Hyprland IPC | `hyprland_ipc.rs` | IMPLEMENTED |
| Window manager | `window_manager.rs` | IMPLEMENTED |
| Graphics service | `service.rs` | IMPLEMENTED |
| Real DMA-BUF import | NOT TESTED | No compositor running |
| Live DMA-BUF presentation | NOT TESTED | No Android container |

---

## 3. VMware Graphics Limitations

| Limitation | Impact |
|------------|--------|
| No NVIDIA RTX 2060 SUPER passthrough | Cannot test NVIDIA DMA-BUF |
| VMware SVGA virtual graphics only | Software rendering, not GPU-accelerated |
| No `zwp_linux_dmabuf_v1` in WSLg | Cannot test DMA-BUF import in WSL |
| No direct GPU access | Zero-copy rendering not possible |

---

## 4. Graphics Capabilities (Documented, Not Verified)

| Capability | Status | Notes |
|------------|--------|-------|
| DMA-BUF import via zwp_linux_dmabuf_v1 | SOURCE EXISTS | Not tested with real compositor |
| wl_surface lifecycle | SOURCE EXISTS | Not tested with live compositor |
| Per-app Wayland surfaces | SOURCE EXISTS | Not tested |
| Buffer release tracking | SOURCE EXISTS | Not tested |
| EGL/Vulkan | NOT INVESTIGATED | VMware SVGA limitations |
| NVIDIA DMA-BUF | NOT CLAIMED | No GPU passthrough |
| Zero-copy rendering | NOT CLAIMED | VMware limitation |

---

## 5. Required Capabilities (Future)

| Capability | Status |
|------------|--------|
| Independent Android app windows | NOT IMPLEMENTED |
| Window focus | NOT IMPLEMENTED |
| Resize | NOT IMPLEMENTED |
| Fullscreen | NOT IMPLEMENTED |
| Keyboard input | NOT IMPLEMENTED |
| Mouse input | NOT IMPLEMENTED |
| Touch input | NOT IMPLEMENTED |
| Clipboard | NOT IMPLEMENTED |
| Audio | NOT IMPLEMENTED |
| Notifications | NOT IMPLEMENTED |

---

## 6. Files Created

- `android/MAI_M3_16_8_HYPRLAND_GRAPHICS_VALIDATION.md` — this document

No source code changes.