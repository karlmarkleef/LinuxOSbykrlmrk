# MAI M3.14 Phase C — AOSP Reuse Analysis

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase investigates which Android Open Source Project (AOSP) components can be reused independently for MAI's Android integration, and which require a full Android system (SurfaceFlinger, etc.) to function. The goal is to determine whether MAI can acquire Android application buffers without running a full Android system.

## 2. AOSP Component Analysis

### 2.1 AHardwareBuffer (NDK API 26+)

| Property | Value |
|----------|-------|
| Public API | Yes (android/hardware_buffer.h) |
| Requires SurfaceFlinger | No (can be allocated standalone) |
| DMA-BUF Export | Yes (via AHardwareBuffer_getNativeHandle → native_handle_t) |
| LLNDK System API | Yes (libnativewindow.so) |
| Can work standalone | **YES** |

**Conclusion:** AHardwareBuffer is the key acquisition path. It does NOT require SurfaceFlinger to allocate buffers. An agent can allocate its own AHardwareBuffer or receive one from a producer via AImageReader.

### 2.2 AImageReader / AImage (NDK API 24+/26+)

| Property | Value |
|----------|-------|
| Public API | Yes (media/NdkImageReader.h, media/NdkImage.h) |
| Requires SurfaceFlinger | Indirectly (needs a producer) |
| DMA-BUF Export | Yes (via AImage_getHardwareBuffer → AHardwareBuffer) |
| Can work standalone | **NO** — needs a producer (camera, media codec, app) |

**Conclusion:** AImageReader is useful IF a cooperating producer exists, but cannot acquire buffers from arbitrary Android apps on its own.

### 2.3 SurfaceFlinger

| Property | Value |
|----------|-------|
| Public API | No (system service) |
| Requires Android System | YES (full Android userspace) |
| DMA-BUF Export | Indirectly (via GraphicBuffer → native_handle_t) |
| Can work standalone | **NO** — requires full Android userspace |

**Conclusion:** SurfaceFlinger cannot be used standalone. It requires the full Android system (init, zygote, Binder, etc.).

### 2.4 BufferQueue

| Property | Value |
|----------|-------|
| Public API | No (internal Android framework) |
| Requires SurfaceFlinger | Indirectly |
| DMA-BUF Export | Via GraphicBuffer → native_handle_t |
| Can work standalone | **NO** — requires SurfaceFlinger |

**Conclusion:** BufferQueue cannot be used standalone. It requires SurfaceFlinger to act as consumer.

### 2.5 Gralloc HAL

| Property | Value |
|----------|-------|
| Public API | No (HAL interface) |
| Requires Android System | Yes (HAL interface) |
| DMA-BUF Export | Yes (allocates DMA-BUF fds) |
| Can work standalone | **NO** — requires HAL implementation |

**Conclusion:** gralloc cannot be used standalone. It requires a HAL implementation and Android system services.

### 2.6 Hardware Composer (HWC) HAL

| Property | Value |
|----------|-------|
| Public API | No (HAL interface) |
| Requires Android System | Yes (HAL interface) |
| DMA-BUF Export | Yes (consumes DMA-BUF fds for composition) |
| Can work standalone | **NO** — requires Android system |

**Conclusion:** HWC cannot be used standalone. It requires Android system services.

### 2.7 Binder IPC

| Property | Value |
|----------|-------|
| Public API | Partial (libbinder, libbinder_ndk) |
| Requires Kernel Module | YES (binder_linux) |
| Requires Android System | For services (SurfaceFlinger, etc.) |
| Can work standalone | **NO** — binder needs kernel module and Android services to talk to |

**Conclusion:** Binder cannot be used standalone in the current WSL2 environment (binder_linux module not available). Even if it were, it requires Android system services to communicate with.

## 3. Feasibility Matrix

| Component | Can Run Standalone? | Requires Container? | Requires Kernel Module? | MAI Can Use It? |
|-----------|---------------------|---------------------|------------------------|-----------------|
| AHardwareBuffer | YES (allocator) | NO (standalone alloc) | NO | YES |
| AImageReader | NO (needs producer) | YES | NO | YES (with cooperating producer) |
| SurfaceFlinger | NO | YES | YES | NO |
| BufferQueue | NO | YES | YES | NO |
| Gralloc HAL | NO | YES | YES | NO |
| HWC HAL | NO | YES | YES | NO |
| Binder IPC | NO | YES | YES (binder_linux) | NO |

## 4. Feasible Acquisition Paths

### Path A: Agent-Owned Buffer (Development Only)

```
MAI Agent → AHardwareBuffer_allocate() → DMA-BUF fd → SCM_RIGHTS → MAI Host
```

**Pros:**
- No Android container required
- No SurfaceFlinger required
- Full control over buffer lifecycle
- Proven protocol (M3.7 implementation)

**Cons:**
- Does NOT acquire application frames
- Synthetic/test content only
- Cannot claim "real Android app buffer" acquisition

**Verdict:** Suitable for development and loopback testing only. Cannot claim real app buffer acquisition.

### Path B: Cooperating Producer via AImageReader

```
Android App → AImageReader (producer) → MAI Agent (consumer) → DMA-BUF fd → MAI Host
```

**Pros:**
- Real Android app produces buffers
- Uses public NDK APIs (AImageReader, AImage_getHardwareBuffer)
- DMA-BUF fd transfer via SCM_RIGHTS
- No SurfaceFlinger modification required

**Cons:**
- Requires app cooperation (app must render to AImageReader surface)
- Cannot acquire buffers from arbitrary apps
- Requires Android container for app execution

**Verdict:** Viable for cooperative apps. Cannot claim arbitrary app capture.

### Path C: SurfaceFlinger Integration (Full Android)

```
Android App → SurfaceFlinger → GraphicBuffer → DMA-BUF fd → MAI Host
```

**Pros:**
- Can acquire buffers from ANY Android app
- No app cooperation required
- Complete Android graphics stack

**Cons:**
- Requires full Android system (SurfaceFlinger, gralloc, HWC)
- Requires binder kernel module
- Requires container (Waydroid or similar)
- Complex integration
- Requires kernel module (binder_linux) not available in WSL2

**Verdict:** Not feasible in current environment. Requires full Android system.

## 6. Recommended Architecture

**Primary Path: Android Agent + Cooperating Producer (Approach B)**

The MAI Android agent uses `AImageReader` as the buffer consumer. An Android application (cooperating producer) renders into an `ANativeWindow` backed by the agent's `AImageReader`. The agent acquires `AImage` objects via `AImageReader_acquireNextImage()`, extracts the `AHardwareBuffer` via `AImage_getHardwareBuffer()`, extracts the DMA-BUF fd via `AHardwareBuffer_getNativeHandle()`, and sends it via `SCM_RIGHTS` to the MAI host listener.

This approach:
- Uses only public NDK APIs (API 26+)
- Does not require SurfaceFlinger modification
- Does not require replacing SurfaceFlinger
- Can acquire frames from any cooperating Android app
- Cannot claim arbitrary app acquisition (requires app cooperation)

### 7. Files Created

- `android/MAI_M3_14_PHASE_C_AOSP_REUSE_ANALYSIS.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.14-D — Waydroid Comparison, to compare MAI's architecture with Waydroid, Anbox, and other Android-on-Linux solutions.
