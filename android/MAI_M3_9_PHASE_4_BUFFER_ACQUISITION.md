# MAI M3.9 Phase 4 — Buffer Acquisition

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Test `ImageReaderBufferSource` using the cooperating Android test application. Verify the complete buffer acquisition path from Android app to DMA-BUF fd.

## 2. Verification Checklist

| # | Check | Method | Expected Result |
|---|-------|--------|-----------------|
| 1 | ImageReader receives actual frames | `AImageReader_acquireNextImage()` returns non-NULL | Valid `AImage*` |
| 2 | Buffer metadata is correct | `AImage_getWidth/Height/Timestamp()` | Matches configured values |
| 3 | Buffer dimensions correct | Compare with app-configured width/height | Exact match |
| 4 | Pixel format correct | `AHardwareBuffer_describe().format` | Matches `AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM` |
| 5 | Stride correct | `AHardwareBuffer_describe().stride` | >= width * bytes_per_pixel |
| 6 | Buffer lifetime correct | `AImage_delete()` releases buffer | No leaks, fd still valid until release |
| 7 | Synchronization correct | Release fence handling | Fence signaled before buffer reuse |
| 8 | Native handle extraction works | `AHardwareBuffer_getNativeHandle()` | Non-NULL `native_handle_t*` |
| 9 | DMA-BUF export works | `handle->data[0]` is valid DMA-BUF fd | `fcntl(F_GETFD)` succeeds |
| 10 | Unsupported buffers produce precise errors | Missing fd, NULL handle | Error logged, buffer skipped |

## 3. Key API Investigation

### 3.1 AHardwareBuffer (NDK API 26+)

| Function | Header | Status |
|----------|--------|--------|
| `AHardwareBuffer_allocate` | `android/hardware_buffer.h` | Public NDK API |
| `AHardwareBuffer_describe` | `android/hardware_buffer.h` | Public NDK API |
| `AHardwareBuffer_acquire/release` | `android/hardware_buffer.h` | Public NDK API |
| `AHardwareBuffer_lock/unlock` | `android/hardware_buffer.h` | Public NDK API |

### 3.2 AHardwareBuffer_getNativeHandle — CRITICAL FINDING

| Aspect | Detail |
|--------|--------|
| Declared in public NDK header | **NO** — not in `android/hardware_buffer.h` |
| LLNDK system API | **YES** — confirmed in `libnativewindow.map.txt` |
| Exported by | `libnativewindow.so` |
| Available since | API 26 |
| Forward-declared in agent | `native_handle_compat.h` |

**Do not assume** an Android native handle is equivalent to a DMA-BUF fd. The `native_handle_t` contains:
- `handle->data[0..numFds-1]` — file descriptors (typically DMA-BUF fds, one per plane)
- `handle->data[numFds..numFds+numInts-1]` — integer metadata

The first fd (`data[0]`) is the primary plane DMA-BUF fd.

### 3.3 AHardwareBuffer_sendHandleToUnixSocket — NOT USED

| Aspect | Detail |
|--------|--------|
| What it sends | Flattened `GraphicBuffer` metadata + ALL fds |
| Magic | `GB01` (not MAI `0x4D414942`) |
| Fd count | `getFdCount()` — can be > 1 for multi-planar |
| MAI protocol compatibility | **NO** — MAI v1 uses 48-byte header + exactly one fd |

**Decision:** The agent does NOT use `AHardwareBuffer_sendHandleToUnixSocket`. It manually extracts `handle->data[0]`, `dup()`s it, and sends via its own `SCM_RIGHTS` implementation matching MAI protocol v1.

### 3.4 AImageReader Path

| Function | Header | API | Purpose |
|----------|--------|-----|---------|
| `AImageReader_newWithUsage` | `media/NdkImageReader.h` | 26 | Create reader with usage flags |
| `AImageReader_getWindow` | `media/NdkImageReader.h` | 24 | Get `ANativeWindow*` for producer |
| `AImageReader_acquireNextImage` | `media/NdkImageReader.h` | 24 | Acquire next `AImage` |
| `AImage_getHardwareBuffer` | `media/NdkImage.h` | 26 | Get `AHardwareBuffer*` from `AImage` |
| `AImage_getWidth/Height/Timestamp` | `media/NdkImage.h` | 24 | Query image metadata |
| `AImage_delete/deleteAsync` | `media/NdkImage.h` | 24/26 | Release image |

## 4. Exportability Reporting

The agent checks each buffer before sending:

| Check | Failure reason reported |
|-------|------------------------|
| `buffer == NULL` | `buffer_is_null` |
| `getNativeHandle()` returns NULL | `native_handle_unavailable` |
| `handle->numFds == 0` | `no_dma_buf_fd` |
| `handle->numFds > 1` | `multi_plane_single_fd_limit` (primary plane sent, limitation noted) |
| `dup()` fails | `fd_duplication_failed` |
| Format not mappable to DRM fourcc | `unsupported_format` |

On failure: log the reason, skip the buffer, **never** fall back to CPU copy.

## 5. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android test app | Phase 3 not implemented | Cannot test with real frames |
| No Android runtime | Phase 1 blocked | Cannot execute agent |
| No DMA-BUF-capable compositor | WSLg lacks `zwp_linux_dmabuf_v1` | Cannot validate import |
| `getNativeHandle()` not in public NDK | Forward-declared only | Links at runtime on device |

## 6. Files Changed / Created

- `android/MAI_M3_9_PHASE_4_BUFFER_ACQUISITION.md` — this document

No source code changes in this phase.

## 7. Next Steps

When an Android environment is available:

1. Deploy the MAI agent (cross-compiled binary)
2. Deploy and run the test application
3. Verify each checklist item above
4. Document actual results with logs
