# MAI M3.14 Phase D — Waydroid and Alternative Approaches Comparison

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase compares MAI's acquisition architecture with existing Android-on-Linux solutions: Waydroid, Anbox, Android Emulator, and ChromeOS Android integration. The goal is to determine the most viable path for MAI's Android buffer acquisition while avoiding over-reliance on any single third-party component.

## 2. Approach Comparison

### 2.1 Waydroid

Waydroid is a container-based approach that runs a full Android system inside an LXC container on Linux.

**Architecture:**
```
Waydroid Container (LXC)
├── Android System (init, zygote, SurfaceFlinger, etc.)
│   ├── Binder (kernel module required)
│   ├── Ashmem/memfd
│   ├── gralloc HAL
│   ├── SurfaceFlinger
│   └── Android apps
└── Waydroid Container Manager (host)
    ├── LXC container management
    ├── Waydroid session (Wayland client)
    └── Wayland socket sharing
```

**Waydroid DMA-BUF Path:**
```
Android App → SurfaceFlinger (in container)
    ↓ DMA-BUF fd (via GraphicBuffer → native_handle_t)
Waydroid Session (Wayland client in container)
    ↓ Wayland socket (shared with host)
MAI Host Listener (Unix socket, SCM_RIGHTS)
    ↓ GraphicsService → Wayland compositor (Hyprland)
```

**Advantages:**
- Full Android compatibility (all apps)
- Proven, production-ready solution
- Complete Android graphics stack
- Active development and community

**Disadvantages:**
- Requires binder_linux kernel module (NOT available in WSL2)
- Requires ashmem or memfd
- Requires full Android system (heavy)
- Waydroid has its own Wayland compositor (may conflict with MAI's Hyprland)
- Complex container management
- Package dependencies failed in WSL2 environment (pipewire-session-manager, pulse-native-provider HTTP 404)

**Feasibility in Current Environment:** BLOCKED (no binder kernel module, package install fails)

### 2.2 Anbox

Anbox runs Android in a LXC container with a custom Android kernel.

**Architecture:**
```
Android Container (LXC + custom kernel)
├── Android System (full ART, SurfaceFlinger, etc.)
└── Waydroid-like container management
```

**Advantages:**
- Full Android compatibility
- Full Android graphics stack

**Disadvantages:**
- Requires custom kernel (binder, ashmem)
- No longer actively maintained
- Requires kernel module loading
- Complex setup

**Feasibility in Current Environment:** BLOCKED (requires custom kernel, no kernel module support in WSL2)

### 2.3 Android Emulator (QEMU-based)

**Architecture:**
```
Android Emulator (QEMU + Android System Image)
├── Full Android System
├── QEMU Emulated Hardware
└── Host Display (VNC or direct)
```

**Advantages:**
- Complete Android system
- Well-documented
- Google-supported

**Disadvantages:**
- Requires QEMU (not installed in WSL2)
- Requires KVM for performance (not available in WSL2)
- No direct DMA-BUF sharing with host (emulated graphics)
- Slow without KVM acceleration

**Feasibility in Current Environment:** BLOCKED (no QEMU, no KVM, no Java/SDK)

### 2.4 ChromeOS Android Integration

**Architecture:**
```
ChromeOS (Linux) → ARC++ (Android Runtime in Container)
└── Android System (ART, SurfaceFlinger, etc.)
```

**Advantages:**
- Production-proven (millions of Chromebooks)
- Deep Linux integration
- DMA-BUF sharing between Android and ChromeOS

**Disadvantages:**
- ChromeOS-specific, not portable
- Requires ChromeOS kernel modifications
- Not available as standalone software

**Feasibility in Current Environment:** NOT APPLICABLE (ChromeOS-specific)

## 6. Comparison Summary

| Criterion | MAI + Waydroid | AOSP-based MAI | Android Emulator | ChromeOS ARC++ |
|-----------|---------------|----------------|------------------|----------------|
| Android compatibility | High (full system) | High (full system) | High (full system) | High (ChromeOS-specific) |
| Binder kernel required | Yes | Yes | Yes | Yes |
| GPU passthrough required | Recommended | Recommended | Required (for performance) | Required (ChromeOS-specific) |
| DMA-BUF sharing | Via Wayland socket | Via Wayland socket | Via emulated GPU | Via ChromeOS DMA-BUF |
| Host DMA-BUF import | Yes (MAI listener) | Yes (MAI listener) | No (emulated) | Yes (ChromeOS-specific) |
| Waydroid dependency | Yes | No | No | No |
| NDK r27c compatible | Yes | Yes | Yes | No (ChromeOS-specific) |
| Can run in WSL2 | NO (no binder) | NO (no binder) | NO (no QEMU/KVM) | NO (ChromeOS-specific) |
| Maintenance burden | Medium | High | Low | N/A (ChromeOS) |
| Can run standalone | Yes (with container) | Yes | Yes | No |

## 7. Recommended Architecture

**Recommended: MAI + Waydroid (Hybrid)**

MAI provides the host-side graphics bridge (DMA-BUF import via `zwp_linux_dmabuf_v1`), while Android applications run inside Waydroid container. The Android agent running inside Waydroid acquires DMA-BUF fds and sends them to the MAI host via `SCM_RIGHTS` over Unix socket.

**Architecture:**
```
Waydroid Container (LXC + Android)
┌─────────────────────────────────────┐
│  Android App (ART process)          │
│  └─► SurfaceFlinger (consumer)      │
│        └─ BufferQueue               │
│  AHardwareBuffer_getNativeHandle()  │
│  → dup() → SCM_RIGHTS send          │
└─────────────────────────────────────┘
           │ Unix domain socket
           │ SOCK_SEQPACKET + SCM_RIGHTS
           ▼
Linux Host (MAI)
┌─────────────────────────────────────┐
│  Android Listener (SOCK_SEQPACKET)  │
│  └─ SO_PEERCRED verification        │
│  └─ GraphicsServiceConsumer         │
│         ↓ GraphicsService           │
│  GraphicsService (dedicated thread) │
│  └─ present_android_buffer()        │
│  └─ zwp_linux_dmabuf_v1 import      │
│  WaylandSurface::new_dmabuf()       │
│  └─ wl_buffer created               │
│  └─ wl_surface.attach() + commit()  │
│         ↓ Wayland protocol          │
│  Hyprland Compositor                │
│  └─ Physical Display                │
└─────────────────────────────────────┘
```

**Why This Architecture:**
- Waydroid provides a complete Android system (ART, SurfaceFlinger, apps)
- MAI focuses on the host-side graphics bridge (DMA-BUF import)
- Clear separation of concerns
- MAI does not need to reimplement Android system services
- Can use Waydroid as a reference implementation for Android graphics

## 6. Critical Limitation: NVIDIA DMA-BUF in VMware

**Critical:** VMware virtual graphics do **not** provide direct NVIDIA GPU access. The RTX 2060 SUPER is **not** visible to the VM. NVIDIA DMA-BUF support cannot be validated in the VM.

**Architecture Limitation:**
- VMware SVGA graphics → No DMA-BUF export to host
- NVIDIA GPU passthrough → Not configured in WSL2
- DMA-BUF import in VM → Possible (software rendering) but not NVIDIA-specific
- Real DMA-BUF performance testing → Not possible in VM

**Implication:** The MAI Android agent can run in a Waydroid container inside a VMware VM, and DMA-BUF fds can be transferred to the host. However, the compositor (Hyprland running in the VM or on the host) will be using VMware virtual graphics, not real NVIDIA GPU. This means:
- DMA-BUF import will work (software rendering)
- GPU-accelerated presentation will NOT work
- Performance will be software-rendered, not GPU-accelerated
- NVIDIA-specific DMA-BUF optimizations cannot be tested

**Recommendation:** Use VMware VM for software-level validation of the acquisition pipeline. For hardware-accelerated DMA-BUF validation, bare-metal Linux with NVIDIA GPU is required.

## 7. Files Created

- `android/MAI_M3_14_PHASE_D_WAYDROID_COMPARISON.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.14-E — APK Installation Design, to design how Android applications will be installed and launched in the Android runtime.
