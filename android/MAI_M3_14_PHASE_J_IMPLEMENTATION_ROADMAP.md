# MAI M3.14 Phase J — Implementation Roadmap

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the implementation roadmap for MAI's Android graphics acquisition pipeline. All classifications are based on the M3.7–M3.13 audit and research phases.

## 2. Component Classification

### 2.1 Already Implemented (Source Code Exists)

| Component | Status | Environment Blocker? | Notes |
|-----------|--------|---------------------|-------|
| Rust Wayland Bridge | IMPLEMENTED | Yes (no `zwp_linux_dmabuf_v1` in WSLg) | Real Wayland connection, registry discovery |
| DMA-BUF Import Path | IMPLEMENTED | Yes (no compositor with `zwp_linux_dmabuf_v1`) | `zwp_linux_dmabuf_v1` import path |
| wl_surface Lifecycle | IMPLEMENTED | Yes (no live compositor) | Surface lifecycle |
| Android DMA-BUF Protocol | IMPLEMENTED | No (no real Android agent) | 48-byte header, SCM_RIGHTS, SO_PEERCRED |
| Host Socket Listener | IMPLEMENTED | No (no Android agent) | Real socket listener, peer verification |
| Graphics Service Thread | IMPLEMENTED | No (no real frames to present) | Dedicated thread |
| Android Agent Source | IMPLEMENTED (source only) | Yes (no Android container) | C++ source, cross-compiles |
| Android Agent Cross-Compile | COMPLETE | N/A (build only) | aarch64 + x86_64 |

### 2.2 Not Implemented (Environment Blocked)

| Component | Status | Blocker | Resolution |
|-----------|--------|---------|------------|
| Android Container (Waydroid) | BLOCKED | No binder/ashmem kernel modules | Native Linux + kernel modules |
| Android Agent Execution | BLOCKED | No Android container | Deploy agent to container |
| Real DMA-BUF fd from Android | BLOCKED | No Android runtime | Deploy agent to container |
| Live DMA-BUF Import | BLOCKED | No compositor with `zwp_linux_dmabuf_v1` | Native Linux + Hyprland |
| Hyprland Compositor | BLOCKED | Not installed | Install Hyprland on native Linux |
| NVIDIA DMA-BUF | BLOCKED | No NVIDIA GPU in WSL2 | Bare-metal Linux with NVIDIA GPU |
| First Real Android Frame | BLOCKED | Full pipeline unavailable | Full pipeline required |
| Zero-Copy Proof | BLOCKED | Requires hardware path | Live hardware needed |
| GPU Performance Metrics | BLOCKED | Requires hardware | Real GPU hardware |

## 3. Implementation Roadmap

### 3.1 Phase M3.14 — Source Audit & Design (CURRENT)

| Task | Status | Dependencies |
|------|--------|------------|
| Android Environment Audit | COMPLETE | None |
| Android Runtime Research | COMPLETE | Phase A |
| AOSP Reuse Analysis | COMPLETE | Phase B |
| Waydroid Comparison | COMPLETE | Phase C |
| APK Management Design | COMPLETE | Phase E |
| Native Window Integration Design | COMPLETE | Phase F |
| Graphics Architecture | COMPLETE | Phase G |
| Kernel Requirements | COMPLETE | Phase H |
| Security Model | COMPLETE | Phase I |
| Implementation Roadmap | COMPLETE | Phase J |
| Regression Results | COMPLETE | Phase K |
| Final Report | COMPLETE | Phase L |

### 3.2 Phase M3.15+ — Implementation (Future)

When hardware becomes available:

| Priority | Task | Dependencies | Estimated Effort |
|----------|------|--------------|------------------|
| 1 | Install native Linux (Arch) on dedicated disk | User authorization | High |
| 2 | Install NVIDIA drivers (`nvidia-drm.modeset=1`) | Native Linux | Low |
| 3 | Install Hyprland | Native Linux | Low |
| 4 | Install Waydroid with binder/ashmem kernel modules | Native Linux + kernel modules | High |
| 5 | Deploy Android Agent to Waydroid | Android container + NDK build | Medium |
| 6 | Configure socket path between container and host | Android container + host | Low |
| 7 | Configure `SO_PEERCRED` UID mapping | Android container + host | Low |
| 8 | Test real DMA-BUF fd transfer | Full pipeline | Medium |
| 9 | Test DMA-BUF import into Hyprland | Full pipeline | Medium |
| 10 | Achieve first real Android frame | Full pipeline | Medium |
| 11 | Measure zero-copy proof | Live hardware path | Medium |
| 12 | Measure performance (FPS, latency) | Live hardware | Medium |

## 4. Dependency Graph

```
Android Container (Waydroid)
    ↓
Kernel Modules (binder, ashmem)
    ↓
Native Linux Kernel
    ↓
Native Linux Installation
    ↓
User Authorization (disk formatting)

MAI Android Agent
    ↓ requires
Android Container (for real buffers)
    ↓ requires
NDK r27c (already available)

MAI Host Listener
    ↓ requires
Android Agent (for real fds)
    ↓ requires
Android Container

Wayland DMA-BUF Import
    ↓ requires
Compositor with zwp_linux_dmabuf_v1
    ↓ requires
Hyprland on Native Linux
    ↓ requires
Native Linux Installation

First Android Frame
    ↓ requires
All of the above
```

## 5. Critical Path

```
User Authorizes Linux Installation
    ↓
Install Arch Linux on PHYSICALDRIVE1
    ↓
Install NVIDIA Drivers (nvidia-drm.modeset=1)
    ↓
Install Hyprland
    ↓
Install Waydroid with binder/ashmem kernel modules
    ↓
Deploy MAI Android Agent to Waydroid
    ↓
Configure socket path + SO_PEERCRED UID mapping
    ↓
Test real DMA-BUF fd transfer
    ↓
Test DMA-BUF import into Hyprland
    ↓
First Real Android Frame on Physical Display
```

## 6. Risk Assessment

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| Waydroid binder module not available | Medium | High | Use NDK r27c, test with agent-owned buffers first |
| NVIDIA DMA-BUF issues | Medium | High | Test with software rendering first |
| Waydroid package install fails | Medium | Medium | Try alternative container (LXC directly) |
| Socket permission issues | Low | Medium | Configure UID mapping carefully |
| Waydroid graphics issues | Medium | High | Test with software rendering first |
| Performance too low in VM | High | Medium | Use bare-metal Linux instead of VM |

## 7. Files Created

- `android/MAI_M3_14_PHASE_J_IMPLEMENTATION_ROADMAP.md` — this document

No source code changes in this phase.

## 8. Next Steps

When user authorizes Linux installation:
1. Install Arch Linux on PHYSICALDRIVE1 (Lexar 256 GB SSD)
2. Install NVIDIA drivers with `nvidia-drm.modeset=1`
3. Install Hyprland
4. Install Waydroid with binder/ashmem kernel modules
5. Deploy MAI Android Agent to Waydroid
6. Configure socket path and UID mapping
7. Test full pipeline end-to-end
