# MAI M3.8 Phase 2 — Android Acquisition Architecture

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** No Android container available (see Phase 0 audit). Architecture designed for future container deployment.

## 1. Scope

Design the production acquisition architecture that:
1. Acquires actual Android application graphics buffers.
2. Preserves dimensions, pixel format, stride, DRM modifier, plane information.
3. Handles synchronization fences.
4. Tracks buffer lifecycle.
5. Detects invalid buffers and reports precise export failure reasons.
6. Supports application start and stop.
7. Does not assume every Android buffer is directly exportable as DMA-BUF.
8. Defines a clear interface between Android-side acquisition and the existing Rust MAI host.

## 2. Design Principles

- **No silent CPU-copy fallback.** If a buffer cannot be exported as DMA-BUF, the agent reports the precise reason. It never silently copies pixels and calls it zero-copy.
- **Protocol v1 compatibility.** The agent reuses the existing MAI Android DMA-BUF protocol v1 (48-byte LE header, magic `0x4D414942`, version 1, exactly one `SCM_RIGHTS` fd). No protocol change is required for the single-fd case.
- **Explicit exportability reporting.** The agent reports whether each buffer is DMA-BUF-exportable and why not if not.
- **Single ownership.** `OwnedFd` on the host side; `dup()` on the agent side so the recipient gets an independent reference.
- **No synthetic FDs in production.** Synthetic fds only in unit tests.

## 3. System Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                      ANDROID CONTAINER                          │
│  ┌─────────────┐    SCM_RIGHTS + 48-byte header    ┌───────────┐│
│  │  Android App│ ────────────────────────────────►│  Agent    ││
│  │ (producer)  │    via AImageReader window        │  (C++/NDK)││
│  └─────────────┘                                   └─────┬─────┘│
│  AHardwareBuffer  ◄─── AImage_getHardwareBuffer   DMA-BUF fd   ││
│  (from AImage)                                          (dup'd) ││
└─────────────────────────────────────────────────────────────────┘
                                                     Unix socket
                                                           ▼
┌─────────────────────────────────────────────────────────────────┐
│                      LINUX HOST (MAI)                           │
│  ┌─────────────┐  SO_PEERCRED  ┌──────────────┐  GraphicsService│
│  │ AndroidListener│◄────────────│  socket accept│ (dedicated thrd)│
│  │ (Rust)      │  UID/GID check │ (SOCK_SEQPACKET)│ present_dmabuf│
│  └──────┬──────┘                └──────────────┘  Wayland import │
│         │ 48-byte header + OwnedFd                              │
│         ▼                                                       │
│  ┌─────────────┐  zwp_linux_dmabuf_v1  ┌─────────────────────┐│
│  │ WaylandSurface│◄───────import───────│  wl_buffer / wl_surface││
│  └─────────────┘                       └─────────────────────┘│
└─────────────────────────────────────────────────────────────────┘
```

## 4. Buffer Acquisition Pipeline

### 4.1 Step 1: Buffer Source Selection

The agent is configured at startup with a buffer source mode:

| Mode | Source | Real app frame? | Use case |
|------|--------|-----------------|----------|
| `agent-owned` | `AHardwareBuffer_allocate` + agent renders | No | Development, loopback testing |
| `image-reader` | `AImageReader` + `AImage_getHardwareBuffer` | Yes (if producer is app) | Real app frames via cooperating producer |

### 4.2 Step 2: Acquire AHardwareBuffer

**Agent-owned mode:**
1. `AHardwareBuffer_allocate(&desc, &buffer)` with width, height, format (`AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM`), usage (`GPU_COLOR_OUTPUT` + `READ`/`WRITE`).
2. `AHardwareBuffer_describe` to confirm stride, format, layers.

**Image-reader mode:**
1. `AImageReader_newWithUsage(width, height, AIMAGE_FORMAT_RGBA_8888, usage, maxImages, &reader)`.
2. `AImageReader_getWindow(reader, &window)` → pass `ANativeWindow*` to producer (e.g., set as `Surface` for a `SurfaceView` or `ImageReader` output).
3. `AImageReader_acquireNextImage(reader, &image)` (blocks) or `acquireLatestImage`.
4. `AImage_getHardwareBuffer(image, &buffer)`.
5. `AImage_getWidth/Height/Timestamp` for metadata.

### 4.3 Step 3: Extract DMA-BUF FD

1. `const native_handle_t* handle = AHardwareBuffer_getNativeHandle(buffer)`.
2. Validate `handle != NULL`, `handle->numFds >= 1`.
3. `int dma_buf_fd = dup(handle->data[0])` — duplicate so the recipient owns an independent reference.
4. If `handle->numFds > 1` (multi-planar), record plane count and strides; the MAI protocol v1 carries exactly one fd, so multi-planar buffers must be reported as "multi-planar, single-fd protocol cannot carry all planes" or the agent may send the primary plane fd and note the limitation.

### 4.4 Step 4: Build MAI Header

Encode the 48-byte little-endian header (protocol v1):

| Offset | Size | Field |
|--------|------|-------|
| 0 | 4 | magic `0x4D414942` |
| 4 | 2 | version `1` |
| 6 | 2 | header length `48` |
| 8 | 4 | DRM fourcc (from `AHardwareBuffer_describe.format`) |
| 12 | 4 | width |
| 16 | 4 | height |
| 20 | 4 | stride (bytes) |
| 24 | 8 | DRM modifier (0 if linear/unknown) |
| 32 | 8 | timestamp (ns, from `AImage_getTimestamp` or `CLOCK_MONOTONIC`) |
| 40 | 8 | Android surface ID |

### 4.5 Step 5: Transfer via SCM_RIGHTS

1. Connect to MAI host Unix socket (`SOCK_SEQPACKET`).
2. `sendmsg()` with `SCM_RIGHTS` control message containing the `dup`'d dma_buf_fd, plus the 48-byte header payload.
3. Close the local copy of the `dup`'d fd after send (the recipient now owns it).
4. On error, close all fds and report the error.

### 4.6 Step 6: Buffer Release Tracking

1. After sending, the agent retains the `AHardwareBuffer` reference (`AHardwareBuffer_acquire` if needed).
2. When the producer releases the buffer (or the agent is done with it), call `AImage_delete` / `AImage_deleteAsync(releaseFenceFd)` / `AHardwareBuffer_release`.
3. If a release fence fd is provided, the agent tracks it and can optionally report release latency back to the host (future extension).

## 5. Exportability Reporting

The agent must not assume every `AHardwareBuffer` is DMA-BUF-exportable. Before sending, it checks:

| Check | Failure reason reported |
|-------|------------------------|
| `AHardwareBuffer_getNativeHandle` returns NULL | `native_handle_unavailable` |
| `handle->numFds == 0` | `no_dma_buf_fd` |
| `handle->numFds > 1` (multi-planar) | `multi_plane_single_fd_limit` (primary plane fd sent, limitation noted) |
| Format not mappable to a DRM fourcc MAI supports | `unsupported_format` |
| `dup()` fails | `fd_duplication_failed` |
| Socket send fails | `ipc_send_failed` |

If any check fails, the agent logs the reason and does not send an invalid fd. It does **not** fall back to a CPU copy.

## 6. Host/Agent Interface

### 6.1 Socket Contract

- Socket type: `SOCK_SEQPACKET` (preserves message boundaries).
- One 48-byte header + exactly one fd per `sendmsg`.
- `SCM_RIGHTS` control message for fd transfer.
- Agent connects; host accepts and verifies `SO_PEERCRED`.

### 6.2 Protocol v1 (unchanged from M3.7)

The host's `android_dmabuf.rs` already implements:
- 48-byte LE header parse/validate
- Exactly one fd requirement
- SO_PEERCRED UID verification
- Malformed/missing/extra fd rejection
- `OwnedFd` ownership transfer into `AndroidSurface`

### 6.3 UID/GID Across Container Boundary

- Android container processes run under container-internal UIDs (e.g., `u0_a123` = 10123).
- Across a user namespace, the host sees a **mapped** UID.
- The host listener is configured with the **host-mapped** UID of the agent.
- The agent does not need to know the host UID — the kernel enforces `SO_PEERCRED` on the received socket.

## 7. Lifecycle Management

| Event | Agent action | Host action |
|-------|-------------|-------------|
| Agent start | Connect socket, send hello/handshake | Accept, verify `SO_PEERCRED` |
| Buffer acquired | Send 48-byte header + fd | Receive, validate, route to `GraphicsService` |
| App stop | Close buffer references, release fds | Destroy surface, close fds |
| Agent disconnect | Close socket | Detect `ECONNRESET`/`POLLHUP`, close connection |
| Agent reconnect | Reconnect socket, resume | Accept new connection (idle timeout cleanup) |
| Agent shutdown | Close socket, release all buffers | `shutdown()` listener, remove socket file |

## 8. Error Handling

| Error | Agent behavior | Host behavior |
|-------|---------------|---------------|
| `getNativeHandle` NULL | Log `native_handle_unavailable`, skip buffer | N/A (no fd sent) |
| `numFds == 0` | Log `no_dma_buf_fd`, skip buffer | N/A |
| `dup` fails | Log `fd_duplication_failed`, skip buffer | N/A |
| `sendmsg` fails | Log `ipc_send_failed`, close fds, attempt reconnect | Detect peer close, cleanup |
| Bad header/fd from agent | N/A | Reject datagram, close connection |
| Idle timeout | N/A | Close connection, allow reconnect |

## 9. Files Changed / Created

- `android/MAI_M3_8_PHASE_2_ACQUISITION_ARCHITECTURE.md` — this document

No source code changes in this phase.

## 10. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | No waydroid, lxc, adb, `/system` | Agent cannot execute |
| Missing binder/ashmem kernel modules | `modprobe` fails | Waydroid cannot run |
| No cooperating Android app | No Android runtime | Cannot acquire real app frames yet |
| No live DMA-BUF import target | WSLg Weston lacks `zwp_linux_dmabuf_v1` | Full pipeline cannot be tested |

## 11. Next Steps

1. Implement the Android agent C++ source (Phase 3) using NDK r27c, following this architecture.
2. Cross-compile with `/home/workspace/tools/android-ndk-r27c/toolchains/llvm/prebuilt/linux-x86_64/bin/clang-18`.
3. Host listener integration already exists in M3.7 (`android_listener.rs`) — no changes needed for Phase 3 agent compatibility.
4. Mark execution-dependent phases as BLOCKED BY ENVIRONMENT until a container is available.
