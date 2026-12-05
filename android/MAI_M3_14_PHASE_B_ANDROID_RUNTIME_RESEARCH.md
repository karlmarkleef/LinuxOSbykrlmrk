# MAI M3.14 Phase B — Android Runtime Research

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase investigates the Android runtime architecture required to execute real Android applications inside a Linux environment and route their graphics buffers to MAI's host-side graphics bridge. All research is based on AOSP source code analysis, NDK r27c header files, and Waydroid documentation. No Android container is available in the current environment (see M3.10 Phase 0 environment audit), so all findings are design-level only.

## 2. Android Runtime Architecture Overview

### 2.1 Core Components

Android applications run on the Android Runtime (ART), which is fundamentally different from a standard Linux process. The key components are:

| Component | Purpose | Kernel Dependency |
|-----------|---------|-------------------|
| ART (Android Runtime) | Executes DEX bytecode, manages application lifecycle | Binder, ashmem/memfd |
| Zygote | Pre-forked process template for app processes | Binder, ashmem |
| SurfaceFlinger | System compositor, consumes app buffers via BufferQueue | Binder, DMA-BUF, gralloc |
| BufferQueue | Producer-consumer buffer passing between apps and SurfaceFlinger | Binder, DMA-BUF |
| Gralloc HAL | Graphics memory allocation | DMA-BUF, ion (legacy), ashmem (legacy) |
| Hardware Composer (HWC) HAL | Composites layers for display | DRM/KMS, DMA-BUF |
| AHardwareBuffer | NDK-public hardware buffer abstraction | DMA-BUF via native_handle_t |
| AImageReader | NDK API for camera/video buffer production | DMA-BUF via AHardwareBuffer |

### 2.2 Application Process Model

Each Android application runs in its own Linux process with:
- Unique UID (u0_a123, typically 10000+)
- Own Dalvik/ART VM instance
- Isolated memory space
- Binder threads for IPC
- SurfaceFlinger client connection

Applications communicate with SurfaceFlinger via Binder IPC to:
1. Register their Surface (BufferQueue consumer)
2. Queue buffers to SurfaceFlinger
3. Receive buffer release events

### 2.3 Buffer Flow (Normal Android)

```
Android App (ART process)
    ↓ creates buffer
GraphicBuffer (allocated via gralloc)
    ↓ queues to
BufferQueue (producer side)
    ↓ dequeue
SurfaceFlinger (consumer side)
    ↓ composites
Hardware Composer HAL
    ↓ displays
Physical Display
```

## 2. DMA-BUF Export Path

```
AHardwareBuffer (allocated via gralloc)
    ↓
native_handle_t* (via AHardwareBuffer_getNativeHandle)
    ↓
native_handle->data[0] = DMA-BUF fd (plane 0)
    ↓
dup() for recipient ownership
    ↓
SCM_RIGHTS via Unix domain socket
    ↓
MAI host imports via zwp_linux_dmabuf_v1
```

## 3. AOSP Components Required for Android Apps

To run a real Android application, the following AOSP components must be present:

| Component | API Level | Required for | Notes |
|-----------|-----------|--------------|-------|
| ART (Android Runtime) | API 26+ | Execute DEX bytecode | Required |
| Zygote | API 26+ | App process creation | Required |
| SurfaceFlinger | API 26+ | App buffer consumption | Required |
| BufferQueue | API 26+ | Buffer sharing | Required |
| Gralloc HAL | API 26+ | Buffer allocation | Required |
| Hardware Composer HAL | API 26+ | Display composition | Required |
| AHardwareBuffer | API 26+ | Buffer abstraction | Required (NDK) |
| AImageReader | API 26+ | Camera/video buffers | Optional |
| AImage | API 24+ | Image abstraction | Optional |
| libnativewindow | API 26+ | AHardwareBuffer_getNativeHandle | LLNDK system API |

## 4. Waydroid Architecture Analysis

Waydroid is the most widely used Android-on-Linux container solution. It implements:

### 4.1 Waydroid Architecture

```
Waydroid Container (LXC)
├── Android System (init, zygote, SurfaceFlinger, etc.)
│   ├── Binder driver (kernel module)
│   ├── Ashmem (legacy) or memfd (modern)
│   ├── gralloc HAL
│   ├── Hardware Composer HAL
│   └── Android apps
└── Waydroid Container Manager (host)
    ├── LXC container management
    ├── Waydroid session (Wayland client)
    └── Wayland socket sharing
```

### 4.2 Waydroid Graphics Path

```
Android App → SurfaceFlinger (in container)
    ↓ DMA-BUF fd
Waydroid session (Wayland client in container)
    ↓ Wayland socket (shared with host)
MAI host Wayland client
    ↓ zwp_linux_dmabuf_v1 import
Compositor (Hyprland)
```

### 4.3 Waydroid Requirements

| Component | Status in WSL2 | Status in Native Linux |
|-----------|---------------|------------------------|
| binder kernel module | NOT AVAILABLE | Installable via dkms/AUR |
| ashmem kernel module | NOT AVAILABLE | Installable via dkms/AUR |
| Waydroid package | Available (extra/waydroid 1.6.3-1) | Available |
| Container (LXC) | Not installed | Installable |
| Wayland socket sharing | WSLg (no dmabuf) | Native (full support) |

## 5. Alternative Approaches

### 5.1 Approach A: Full AOSP in Container (Waydroid-like)

**Pros:**
- Full Android compatibility
- All Android APIs available
- Proven technology

**Cons:**
- Requires binder kernel module
- Requires ashmem (or memfd migration)
- Heavy resource usage
- Complex container management
- Still needs graphics export path

### 5.2 Approach B: Minimal Android Runtime (ART only)

**Pros:**
- Lighter weight
- No SurfaceFlinger dependency
- Direct control over buffer acquisition

**Cons:**
- No SurfaceFlinger → no app buffer sharing
- Must implement own buffer queue
- Significant development effort
- Limited app compatibility

### 5.3 Approach C: Hybrid (MAI Graphics Bridge + Waydroid)

**Pros:**
- Reuses Waydroid for Android runtime
- MAI handles DMA-BUF import on host
- Clear separation of concerns

**Cons:**
- Still requires Waydroid container
- Cross-container socket complexity
- Waydroid's own compositor may conflict with MAI

## 6. Recommended Architecture

**Recommended: Hybrid Approach (Option C)**

MAI provides the host-side graphics bridge (DMA-BUF import via zwp_linux_dmabuf_v1), while Android applications run in a container (Waydroid or similar) and export DMA-BUF fds via SCM_RIGHTS to the host listener.

**Architecture Diagram:**

```
Android Container (Waydroid)
┌─────────────────────────────────────┐
│  Android App (ART process)          │
│  └─► SurfaceFlinger (consumer)      │
│        └─► BufferQueue consumer     │
│              ↓ DMA-BUF fd           │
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
│         ↓ zwp_linux_dmabuf_v1       │
│  WaylandSurface::new_dmabuf()       │
│  └─ create_immed() → wl_buffer      │
│  └─ wl_surface.attach() + commit()  │
│         ↓ Wayland protocol          │
│  Hyprland Compositor                │
│  └─ Physical Display                │
└─────────────────────────────────────┘
```

## 7. Files Created

- `android/MAI_M3_14_PHASE_B_ANDROID_RUNTIME_RESEARCH.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.14-C — AOSP Reuse Analysis, to evaluate which AOSP components can be reused independently and which require full Android system integration.
