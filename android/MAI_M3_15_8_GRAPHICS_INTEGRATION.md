# MAI M3.15.8 — Graphics and Native Window Integration

**Status:** SOURCE COMPILES, NOT INTEGRATION TESTED  
**Date:** 2026-11-20  
**Dependency:** Arch Linux installed inside marklinux-main VM, Hyprland, DMA-BUF support

---

## 1. Scope

Prepare and implement the graphics integration pipeline from Android application through to physical display on Hyprland compositor.

## 2. Graphics Pipeline

```
Android Application
→ ART
→ Android Framework
→ Android Graphics Services
→ MAI Graphics Bridge
→ Linux Graphics Stack
→ Wayland
→ Hyprland
```

## 3. Components Status

| Component | Status | Notes |
|-----------|--------|-------|
| Android DMA-BUF protocol | IMPLEMENTED | 48-byte header, SCM_RIGHTS |
| Host socket listener | IMPLEMENTED | SO_PEERCRED verification |
| DMA-BUF import (zwp_linux_dmabuf_v1) | IMPLEMENTED | Source code exists |
| Wayland surface lifecycle | IMPLEMENTED | Source code exists |
| Hyprland IPC | IMPLEMENTED | Source code exists |
| Window manager | IMPLEMENTED | Source code exists |
| Real DMA-BUF fd from Android | BLOCKED | No Android container running |
| Live DMA-BUF import | BLOCKED | No Hyprland running in VM |
| NVIDIA DMA-BUF | BLOCKED | VMware SVGA, no physical GPU |

## 4. VMware Graphics Limitation

**CRITICAL:** The VMware virtual graphics adapter does NOT provide direct RTX 2060 SUPER access.

| Claim | Status | Reason |
|-------|--------|--------|
| NVIDIA GPU validation | NOT CLAIMED | No NVIDIA GPU in VM |
| NVIDIA DMA-BUF compatibility | NOT CLAIMED | No NVIDIA GPU passthrough |
| Zero-copy rendering | NOT CLAIMED | VMware virtual graphics only |
| Native GPU performance | NOT CLAIMED | Software rendering via SVGA |

VMware graphics only for development and tests that the virtual graphics adapter actually supports.

## 5. Required Capabilities (Future)

| Capability | Status |
|------------|--------|
| Independent windows | NOT IMPLEMENTED (no Android runtime) |
| Window focus | NOT IMPLEMENTED |
| Resize | NOT IMPLEMENTED |
| Fullscreen | NOT IMPLEMENTED |
| Keyboard input | NOT IMPLEMENTED |
| Mouse input | NOT IMPLEMENTED |
| Touch input | NOT IMPLEMENTED |
| Clipboard | NOT IMPLEMENTED |
| Audio | NOT IMPLEMENTED |
| Notifications | NOT IMPLEMENTED |

## 6. Files Created

- `android/MAI_M3_15_8_GRAPHICS_INTEGRATION.md` — this document

No source code changes in this phase.