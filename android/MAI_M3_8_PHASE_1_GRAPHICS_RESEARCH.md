# MAI M3.8 Phase 1 — Android Graphics Stack Research

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** No Android container available (see Phase 0 audit). All research is based on AOSP source code and NDK r27c headers.

## 1. Scope

Research how Android manages graphics buffers and evaluate three acquisition approaches:

- **A. Native Android acquisition agent** — an in-container C++ process that acquires buffers via `AHardwareBuffer` / `AImageReader` and exports DMA-BUF fds to the MAI host.
- **B. SurfaceFlinger integration** — intercept buffers as they pass through SurfaceFlinger's BufferQueue.
- **C. Hardware Composer integration** — acquire buffers at HWC compose time.

For each approach, document implementation complexity, permissions, buffer visibility, performance, Waydroid compatibility, Android version dependencies, and whether actual application frames can be acquired.

## 2. Android Graphics Stack Components

### 2.1 AHardwareBuffer (NDK API 26+)

`AHardwareBuffer` is the NDK-public opaque type representing a block of memory accessible by hardware. Key public functions (confirmed in NDK r27c sysroot headers):

| Function | Header | API | Purpose |
|----------|--------|-----|---------|
| `AHardwareBuffer_allocate` | `android/hardware_buffer.h` | 26 | Allocate a hardware buffer from a description |
| `AHardwareBuffer_describe` | `android/hardware_buffer.h` | 26 | Query width, height, layers, format, stride, usage, flags |
| `AHardwareBuffer_getNativeHandle` | `android/hardware_buffer.h` | LLNDK system API | Obtain `const native_handle_t*` backing the buffer |
| `AHardwareBuffer_sendHandleToUnixSocket` | `android/hardware_buffer.h` | 26 | Send flattened `GraphicBuffer` metadata + all fds via `SCM_RIGHTS` |
| `AHardwareBuffer_recvHandleFromUnixSocket` | `android/hardware_buffer.h` | 26 | Receive and reconstruct a `GraphicBuffer` from socket |
| `AHardwareBuffer_lock` / `unlock` | `android/hardware_buffer.h` | 26 | CPU access to buffer pixels |
| `AHardwareBuffer_lockPlanes` | `android/hardware_buffer.h` | 29 | Multi-planar lock with per-plane pointers |
| `AHardwareBuffer_acquire` / `release` | `android/hardware_buffer.h` | 26 | Reference counting |
| `AHardwareBuffer_isSupported` | `android/hardware_buffer.h` | 29 | Query whether a description is supported |
| `AHardwareBuffer_lockAndGetInfo` | `android/hardware_buffer.h` | 29 | Lock and retrieve bytes-per-pixel / bytes-per-stride |

**Critical finding:** `AHardwareBuffer_getNativeHandle` is declared in the public NDK header and is an LLNDK system API, exported by `libnativewindow.so` (confirmed in `libnativewindow.map.txt` line 9). It is available from API 26.

### 2.2 native_handle_t

`native_handle_t` is defined in `system/core/libcutils/native_handle.h`:

```c
typedef struct native_handle {
    int version;     /* sizeof(native_handle_t) */
    int numFds;      /* number of file descriptors at &data[0] */
    int numInts;     /* number of ints at &data[numFds] */
    int data[0];     /* numFds + numInts integers */
} native_handle_t;
```

For a DMA-BUF-backed `AHardwareBuffer`, `handle->data[0]` through `handle->data[numFds-1]` are the DMA-BUF file descriptors (one per plane). `handle->data[numFds]` onward are integer metadata (stride, offset, etc.).

### 2.3 GraphicBuffer (frameworks/native/libs/ui)

`GraphicBuffer` is the C++ wrapper around `AHardwareBuffer` / `native_handle_t` used internally by the Android framework. Key behaviors confirmed from AOSP `GraphicBuffer.cpp`:

- `getFlattenedSize()` returns `(13 + mTransportNumInts) * sizeof(int)` — the flattened form includes 13 ints of metadata plus transport ints.
- `getFdCount()` returns `mTransportNumFds` — the number of DMA-BUF fds.
- `flatten()` writes magic `GB01`, width, height, stride, format, usage, IDs, generation, then copies `handle->data` (fds + ints) into the buffer/fd arrays.
- `unflatten()` reads the flattened form, creates a new `native_handle`, imports via `GraphicBufferMapper::importBuffer`, and stores the imported handle.

**Critical finding:** `AHardwareBuffer_sendHandleToUnixSocket` sends the **entire flattened GraphicBuffer** (magic `GB01`, all metadata, **all** fds from `handle->data`). It does **not** match the MAI protocol (48-byte header + exactly one fd). MAI cannot use this function directly.

### 2.4 BufferQueue and SurfaceFlinger

- **BufferQueue** is the producer-consumer buffer passing mechanism. A producer (app, camera, media codec) queues buffers; a consumer (SurfaceFlinger, video decoder, etc.) dequeues them.
- **SurfaceFlinger** is the system compositor. It consumes BufferQueues from app windows, composites them, and displays the result. SurfaceFlinger runs as a privileged system service (UID `system`, typically `1000`).
- App windows create a `BufferQueue` and give the producer side to the app (via `SurfaceControl`) and the consumer side to SurfaceFlinger.

**Acquisition implication:** To acquire an app's actual framebuffer, an agent would need to either:
1. Be the consumer of the app's BufferQueue (requires SurfaceFlinger cooperation or replacing SurfaceFlinger), or
2. Access the buffer after SurfaceFlinger has consumed it (requires HWC or framebuffer access), or
3. Have the app itself share its buffer (requires app cooperation or a system-level extension).

### 2.5 Hardware Composer (HWC) HAL

HWC is responsible for composing layers and displaying them. It receives buffer handles from SurfaceFlinger. An HWC module could in theory intercept DMA-BUF fds at compose time, but this requires replacing or hooking the vendor HWC HAL — not feasible without root access to a device with an unlockable bootloader.

### 2.6 AImageReader / AImage (NDK API 24+ / 26+)

`AImageReader` produces `AImage` objects backed by `AHardwareBuffer`. Key functions:

| Function | Header | API | Purpose |
|----------|--------|-----|---------|
| `AImageReader_newWithUsage` | `media/NdkImageReader.h` | 26 | Create an image reader with usage flags |
| `AImageReader_getWindow` | `media/NdkImageReader.h` | 24 | Get an `ANativeWindow` to pass to a producer |
| `AImageReader_acquireNextImage` / `acquireLatestImage` | `media/NdkImageReader.h` | 24 | Acquire an `AImage` |
| `AImage_getHardwareBuffer` | `media/NdkImage.h` | 26 | Get the `AHardwareBuffer*` backing an `AImage` |
| `AImage_getWidth` / `getHeight` / `getTimestamp` | `media/NdkImage.h` | 24 | Query image metadata |
| `AImage_delete` / `deleteAsync` | `media/NdkImage.h` | 24 / 26 | Release the image |

This path is viable when an app or camera producer writes into an `ANativeWindow` backed by an `AImageReader`. The agent can then call `AImage_getHardwareBuffer` → `AHardwareBuffer_getNativeHandle` → extract DMA-BUF fd.

## 3. Acquisition Approach Comparison

### Approach A: Native Android Acquisition Agent

**Mechanism:** A C++ agent process runs inside the Android container. It either:
1. Creates its own `AHardwareBuffer` via `AHardwareBuffer_allocate` and renders content (agent-owned buffer), or
2. Acts as a consumer of an `AImageReader` whose `ANativeWindow` is provided by a cooperating producer (app, camera, media codec), acquiring real frames via `AImage_acquireNextImage` → `AImage_getHardwareBuffer` → `AHardwareBuffer_getNativeHandle`.

The agent extracts exactly one DMA-BUF fd from `native_handle->data[0]`, `dup()`s it, builds the MAI 48-byte header, and sends header + fd via `SCM_RIGHTS` to the MAI host listener.

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | Moderate — C++ agent, NDK APIs, SCM_RIGHTS socket client, reconnect logic |
| Permissions | Needs `AHardwareBuffer` access (normal), `AImageReader` (normal); needs socket permission to connect to MAI host socket |
| Buffer visibility | Agent-owned buffers: full visibility. App frames via `AImageReader`: requires producer to route output to agent's reader window |
| Performance | DMA-BUF fd passed by reference via `SCM_RIGHTS`; no pixel copy at FD level; compositor import avoids upload |
| Waydroid compatibility | **Not testable** — no Waydroid container available; waydroid does not expose app `AHardwareBuffer` fds to host |
| Android version dependencies | API 26+ for `AHardwareBuffer`/`AImageReader`/`AImage_getHardwareBuffer` |
| Can acquire arbitrary app frames | **Only with app cooperation** — app must render into `AImageReader` window; agent alone cannot intercept arbitrary app buffers |

### Approach B: SurfaceFlinger Integration

**Mechanism:** Hook into or replace SurfaceFlinger to intercept app buffers as they pass through its consumer BufferQueue.

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | Very high — requires modifying/replacing system service, AOSP build, root access |
| Permissions | System signature / root |
| Buffer visibility | Full — sees all app buffers |
| Performance | Direct DMA-BUF access, no extra copy |
| Waydroid compatibility | No — waydroid runs its own SurfaceFlinger inside the container |
| Android version dependencies | High — SurfaceFlinger internals change between versions |
| Can acquire arbitrary app frames | Yes, but requires system-level modification |

### Approach C: Hardware Composer Integration

**Mechanism:** Hook into HWC HAL to capture DMA-BUF fds at compose time.

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | Very high — vendor-specific HAL, requires root/bootloader unlock |
| Permissions | Root / system |
| Buffer visibility | Full — sees all buffers being composed |
| Performance | Direct DMA-BUF access |
| Waydroid compatibility | No — waydroid uses a software HWC inside the container |
| Android version dependencies | High — HWC HAL versions (1.x, 2.x) differ |
| Can acquire arbitrary app frames | Yes, but requires system-level modification |

## 4. Architecture Decision

**Selected: Approach A (Native Android Acquisition Agent)**

Rationale:
- Approaches B and C require modifying Android system services/HALs, which is impossible without an Android container, root access, and AOSP build tooling — none of which are available in this environment.
- Approach A can be fully implemented as a userspace C++ agent using public NDK APIs (API 26+).
- Approach A works with a **cooperating producer** — an Android app that renders into an `AImageReader` surface and the agent consumes from that reader.
- Approach A clearly distinguishes between **agent-owned buffers** (development/self-contained testing) and **real app frames** (requires app cooperation). This preserves the MAI requirement not to claim full application capture if only agent-owned buffers are available.

**Protocol:** The agent reuses the existing MAI Android DMA-BUF protocol v1 (48-byte LE header, magic `0x4D414942`, version 1, exactly one `SCM_RIGHTS` fd). No protocol change is needed.

## 5. Buffer Source Options for the Agent

| Source | Mechanism | Real app frame? | Notes |
|--------|-----------|-----------------|-------|
| `AHardwareBuffer_allocate` + agent rendering | Agent allocates and renders its own buffer | No | Synthetic; useful for development and loopback testing |
| `AImageReader` + `AImage_getHardwareBuffer` | Producer (app/camera) writes to reader window; agent acquires `AImage` | Yes (if producer is a real app) | Requires app to route output to agent's `ANativeWindow` |
| `AHardwareBuffer_sendHandleToUnixSocket` | Flattened GraphicBuffer + all fds | Yes (if app sends) | **Not used** — does not match MAI protocol (multiple fds, `GB01` magic) |

## 6. Key API Availability Confirmation (NDK r27c)

Verified present in `/home/workspace/tools/android-ndk-r27c/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include/`:

- `android/hardware_buffer.h` — `AHardwareBuffer_allocate`, `describe`, `getNativeHandle`, `sendHandleToUnixSocket`, `recvHandleFromUnixSocket`, `lock`, `unlock`, `acquire`, `release`, `isSupported`
- `media/NdkImage.h` — `AImage_getHardwareBuffer` (API 26), `AImage_getWidth/Height/Timestamp` (API 24)
- `media/NdkImageReader.h` — `AImageReader_newWithUsage` (API 26), `AImageReader_getWindow` (API 24), `AImageReader_acquireNextImage/LatestImage`

`AHardwareBuffer_getNativeHandle` is confirmed as an LLNDK system API in `libnativewindow.map.txt` (line 9), exported by `libnativewindow.so`.

## 7. Files Changed / Created

- `android/MAI_M3_8_PHASE_1_GRAPHICS_RESEARCH.md` — this document

No source code changes in this phase.

## 8. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | No waydroid, lxc, adb, `/system`, `/vendor` | Agent cannot execute; cannot test with real app |
| Missing binder/ashmem kernel modules | `modprobe` fails; no kernel headers | Waydroid cannot run |
| No SurfaceFlinger source access | Not in environment | Approach B/C not implementable here |
| No cooperating Android app | No Android runtime | Cannot acquire real app frames yet |

## 9. Next Steps

1. Write Phase 2 acquisition architecture specifying the agent interface, metadata structures, and host/agent contract.
2. Implement the Android agent C++ source (Phase 3) using NDK r27c.
3. Cross-compile the agent with NDK clang for `x86_64-linux-android` (or `aarch64-linux-android`).
4. Prepare host listener integration (already implemented in M3.7 as `android_listener.rs`).
5. Mark execution-dependent phases as BLOCKED BY ENVIRONMENT until a container is available.
