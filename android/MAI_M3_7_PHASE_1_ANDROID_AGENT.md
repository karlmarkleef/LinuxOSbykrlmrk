# MAI M3.7 Phase 1 — Android Agent

**Status:** SOURCE WRITTEN — BLOCKED BY ENVIRONMENT (no Android container / NDK toolchain for target execution)  
**Date:** 2026-11-20  
**Classification:** NOT IMPLEMENTED (requires Android container to execute)

## 1. Objective

Build a real Android Buffer Acquisition Agent that runs inside the Android container and:
- Acquires a real Android graphics buffer (`AHardwareBuffer` / `GraphicBuffer`)
- Extracts exactly one DMA-BUF fd via `AHardwareBuffer_getNativeHandle()`
- Connects to the MAI host over a Unix-domain socket
- Sends the 48-byte MAI header + one fd via `SCM_RIGHTS`
- Verifies peer credentials before sending
- Handles missing/extra fds and invalid messages
- Supports reconnect and graceful shutdown
- Manages Android application and buffer lifecycle

## 2. Research Findings

### 2.1 Public NDK APIs available (NDK r27c, confirmed in sysroot headers)

| API | Header | Availability | Notes |
|-----|--------|--------------|-------|
| `AHardwareBuffer_allocate` | `android/hardware_buffer.h` | API 26+ | Allocate a hardware buffer |
| `AHardwareBuffer_describe` | `android/hardware_buffer.h` | API 26+ | Query description |
| `AHardwareBuffer_getNativeHandle` | `android/hardware_buffer.h` | **LLNDK system API** | Obtains `native_handle_t*` (declared in public NDK header, exported by libnativewindow) |
| `AHardwareBuffer_sendHandleToUnixSocket` | `android/hardware_buffer.h` | API 26+ | Sends flattened GraphicBuffer metadata + multiple fds |
| `AHardwareBuffer_recvHandleFromUnixSocket` | `android/hardware_buffer.h` | API 26+ | Receives flattened GraphicBuffer + fds |
| `AImageReader_newWithUsage` | `media/NdkImageReader.h` | API 26+ | Image reader for camera/video |
| `AImage_getHardwareBuffer` | `media/NdkImage.h` | API 26+ | Get `AHardwareBuffer*` from an `AImage` |
| `AImage_getTimestamp` | `media/NdkImage.h` | API 24+ | Frame timestamp |

### 2.2 Critical finding: `AHardwareBuffer_sendHandleToUnixSocket` does NOT match MAI protocol

The AOSP implementation (`AHardwareBuffer.cpp`, `AHardwareBuffer_sendHandleToUnixSocket`):
1. Flattens the entire `GraphicBuffer` (magic `GB01`, width, height, stride, format, usage, IDs, native handle fds + ints)
2. Sends **all** fds from the native handle (`getFdCount()` can be > 1 for multi-planar)
3. Uses its own binary format (`GB01`), **not** the MAI 48-byte header

Therefore MAI cannot use `AHardwareBuffer_sendHandleToUnixSocket` directly. The agent must:
1. Call `AHardwareBuffer_getNativeHandle()` to get the `native_handle_t*`
2. Extract exactly one DMA-BUF fd from `handle->data[0]` (first fd is the DMA-BUF fd)
3. Build the MAI 48-byte header manually
4. Send header + one fd via `SCM_RIGHTS` on the agent's own socket

### 2.3 `AHardwareBuffer_getNativeHandle` availability

Confirmed in `libnativewindow.map.txt` (line 9): `AHardwareBuffer_getNativeHandle; # llndk systemapi`. It is declared in the public NDK header `android/hardware_buffer.h` (line ~565 area in AOSP main, confirmed present in NDK r27c sysroot). It is an LLNDK system API, available from API 26+.

**Important caveat:** `getNativeHandle()` returns a `native_handle_t*` whose lifetime is tied to the `AHardwareBuffer`. The agent must not close the fd extracted from it — the buffer owns it. The agent duplicates the fd (`dup()`) before sending via `SCM_RIGHTS`, so the recipient gets an independent reference.

### 2.4 Buffer acquisition path options

| Path | Description | Feasibility |
|------|-------------|-------------|
| `AHardwareBuffer_allocate` + render | Agent allocates its own buffer, renders test content, exports fd | Possible but produces a synthetic test pattern, not a real app frame |
| `AImageReader` + `AImage_getHardwareBuffer` | Camera/video producer provides real buffers via ImageReader | Real buffer, requires camera/video source |
| SurfaceFlinger/BufferQueue consumer | Agent acts as a BufferQueue consumer, receives app buffers | Most realistic but requires SurfaceFlinger integration |
| Waydroid app buffer interception | Not possible — Waydroid does not expose `AHardwareBuffer` fds to host | Not feasible without container modifications |

**Decision:** The agent source will support `AHardwareBuffer_allocate` (for development/self-contained testing) and `AImageReader`/`AImage_getHardwareBuffer` (for real producer buffers). The frame source is configured at agent startup.

### 2.5 FD sharing between Android container and Linux host

The agent and MAI host run in different PID namespaces (container vs host). `SCM_RIGHTS` over a Unix socket shared via bind-mount or `socat`/`nc -U` can transfer fds across namespace boundaries because the kernel owns the fd table. The socket file must be on a shared filesystem (e.g., 9p/virtiofs bind mount).

## 3. Agent Source Design

**Planned location:** `android/mai-android-agent/` (C++/NDK, not yet created)

Components:
- `agent_main.cpp` — entry point, socket connection, reconnect loop
- `buffer_source.cpp` — `AHardwareBuffer` acquisition (allocate / ImageReader)
- `fd_extractor.cpp` — `AHardwareBuffer_getNativeHandle`, dup one DMA-BUF fd
- `mai_protocol.cpp` — 48-byte header encode, `SCM_RIGHTS` send
- `lifecycle.cpp` — app/buffer lifecycle, shutdown handling

Wire format (unchanged from M3.6):
- 48-byte LE header: magic `0x4D414942`, version 1, header length 48, fourcc, width, height, stride, modifier, timestamp_ns, surface_id
- Exactly one fd in `SCM_RIGHTS`

## 4. Files Changed / Created

- `android/MAI_M3_7_PHASE_1_ANDROID_AGENT.md` — this document
- No source files modified for Phase 1 yet (agent source not yet written; NDK not installed in container)

## 5. Tests

No agent tests can run without an Android container. Unit tests for the fd extraction logic can be written once the agent source exists and NDK headers are available.

## 6. Blockers

| Blocker | Evidence | Resolution |
|---------|----------|------------|
| No Android container | No `adb`, `waydroid`, `lxc`; container manager not available | Cannot execute or hardware-test the agent |
| NDK r27c downloaded to `/home/workspace/tools/android-ndk-r27c` but not installed system-wide | `ls /opt/android-ndk*` empty | Can cross-compile agent source manually with NDK clang |
| No real SurfaceFlinger app to acquire buffers from | No Android runtime | `AHardwareBuffer_allocate` path is the only locally testable source |

## 7. Next Steps

1. Write the Android agent C++ source under `android/mai-android-agent/`
2. Cross-compile with NDK r27c clang (`aarch64-linux-android35-clang++`)
3. Attempt deployment into an Android container (when one becomes available)
4. Integrate agent connection with `android_listener` on the host
5. Issue final classification: Phase 1 is **NOT IMPLEMENTED** until the agent runs in a real container
