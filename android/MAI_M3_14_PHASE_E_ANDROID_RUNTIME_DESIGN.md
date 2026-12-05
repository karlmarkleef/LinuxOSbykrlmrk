# MAI M3.14 Phase E — Android Runtime Design

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the Android runtime architecture for running Android applications inside a VMware VM on the host Linux system. All design is based on Phase M3.14-A through M3.14-D findings. No implementation has been performed — this is design documentation only.

## 2. Android Runtime Architecture Options

### 2.1 Option A: Waydroid Container (Recommended)

Waydroid runs a full Android system inside an LXC container on Linux. It provides:

| Component | Status | Notes |
|-----------|--------|-------|
| Android System | Full Android OS | Requires binder/ashmem kernel modules |
| SurfaceFlinger | Android compositor | Runs inside container |
| gralloc HAL | Graphics memory allocation | Requires DMA-BUF support |
| Hardware Composer | Graphics composition | Runs inside container |
| Android apps | Full app compatibility | Runs as normal Android apps |

**Advantages:**
- Full Android compatibility
- Full Android graphics stack (SurfaceFlinger, gralloc, HWC)
- Proven, production-ready solution
- Active development and community

**Disadvantages:**
- Requires binder kernel module (not available in WSL2)
- Requires ashmem kernel module
- Requires full Android system (heavy)
- Requires NVIDIA GPU passthrough for GPU acceleration (not available in VMware)

**Feasibility in VMware VM:** BLOCKED (no binder/ashmem kernel modules in VMware VM kernel, no NVIDIA GPU passthrough)

### 2.2 Approach B: Anbox

**Architecture:**
```
Android Container (LXC + custom kernel)
├── Android System (full ART, SurfaceFlinger, etc.)
└── Container management
```

**Advantages:**
- Full Android compatibility
- Full Android graphics stack

**Disadvantages:**
- Requires custom kernel (binder, ashmem)
- No longer actively maintained
- Requires kernel module loading
- Complex setup

**Feasibility in VMware VM:** BLOCKED (requires custom kernel, no kernel module support in VM)

### 2.3 Approach C: Android Emulator (QEMU-based)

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
- Requires QEMU (not installed in VMware VM)
- Requires KVM for performance (not available)
- No direct DMA-BUF sharing with host (emulated graphics)
- Slow without KVM acceleration

**Feasibility in VMware VM:** BLOCKED (no QEMU, no KVM)

### 2.4 Approach D: ChromeOS ARC++ (Android Runtime in Container)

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

**Feasibility in VMware VM:** NOT APPLICABLE (ChromeOS-specific)

## 5. Recommended Architecture

**Recommended: Waydroid Container (Hybrid)**

MAI provides the host-side graphics bridge (DMA-BUF import via `zwp_linux_dmabuf_v1`), while Android applications run inside Waydroid container. The Android agent running inside Waydroid acquires DMA-BUF fds and sends them to the MAI host via `SCM_RIGHTS` over Unix socket.

**Architecture Diagram:**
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
- MAI focuses on the host-side graphics bridge (DMA-BUF import via `zwp_linux_dmabuf_v1`)
- Clear separation of concerns
- MAI does not need to reimplement Android system services
- Can use Waydroid as a reference implementation for Android graphics

## 6. Critical Limitation: VMware Virtual Graphics

**Critical:** VMware virtual graphics do **not** provide direct NVIDIA GPU access. The RTX 2060 SUPER is **not** visible to the VM. NVIDIA DMA-BUF support cannot be validated in the VM.

**Architecture Limitation:**
- VMware SVGA graphics → No DMA-BUF export to host
- NVIDIA GPU passthrough → Not configured in VMware
- DMA-BUF import in VM → Possible (software rendering) but not NVIDIA-specific
- DMA-BUF import test → Possible (software rendering) but not NVIDIA-specific

**Implication:** The MAI Android agent can run in a Waydroid container inside a VMware VM, and DMA-BUF fds can be transferred to the host. However, the compositor (Hyprland running in the VM or on the host) will be using VMware virtual graphics, not real NVIDIA GPU. This means:
- DMA-BUF import will work (software rendering)
- GPU-accelerated presentation will NOT work
- Performance will be software-rendered, not GPU-accelerated
- NVIDIA-specific DMA-BUF optimizations cannot be tested

**Recommendation:** Use VMware VM for software-level validation of the acquisition pipeline. For hardware-accelerated DMA-BUF validation, bare-metal Linux with NVIDIA GPU is required.

## 7. Files Created

- `android/MAI_M3_14_PHASE_E_ANDROID_RUNTIME_DESIGN.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.14-F — Graphics Pipeline Design, to design the complete graphics pipeline from Android app through Wayland compositor to physical display.
