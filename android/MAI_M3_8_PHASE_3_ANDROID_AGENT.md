# MAI M3.8 Phase 3 — Native Android Agent

**Status:** IMPLEMENTED — SOURCE WRITTEN, CROSS-COMPILED  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** No Android container available (see Phase 0 audit). Agent source is complete and cross-compiles against NDK r27c, but cannot execute without an Android runtime.

## 1. Scope

Implement the Android-side acquisition agent:

- Initialize acquisition subsystem
- Connect to MAI host socket
- Receive lifecycle commands
- Acquire real graphics buffers via `AHardwareBuffer` / `AImageReader`
- Export DMA-BUF FD via `AHardwareBuffer_getNativeHandle()` + `dup()`
- Transfer metadata via 48-byte MAI protocol v1 header
- Transfer FD via `SCM_RIGHTS`
- Track buffer release
- Handle disconnects and reconnect safely
- Shutdown cleanly

## 2. Agent Source Files

All files under `android/mai-android-agent/src/`:

| File | Purpose |
|------|---------|
| `agent_main.cpp` | Entry point, argument parsing, source selection, lifecycle orchestration |
| `buffer_source.h` | Abstract `BufferSource` interface + `BufferFrame` struct |
| `agent_owned_buffer_source.{h,cpp}` | `AHardwareBuffer_allocate`-based source (development/loopback) |
| `image_reader_buffer_source.{h,cpp}` | `AImageReader`-based source (real frames from cooperating producer) |
| `fd_extractor.{h,cpp}` | DMA-BUF fd extraction from `native_handle_t` |
| `mai_protocol.{h,cpp}` | 48-byte MAI header encode + `SCM_RIGHTS` send |
| `agent_lifecycle.{h,cpp}` | Socket connect/reconnect/shutdown, main acquisition loop |
| `native_handle_compat.h` | Forward declarations for `native_handle_t` / `AHardwareBuffer_getNativeHandle` (not in public NDK header) |

## 3. Key Design Decisions

### 3.1 Protocol v1 compatibility

The agent reuses the existing MAI Android DMA-BUF protocol v1 (48-byte LE header, magic `0x4D414942`, version 1, exactly one `SCM_RIGHTS` fd). No protocol change is needed.

Header layout (matches host `android_dmabuf.rs`):

| Offset | Size | Field |
|--------|------|-------|
| 0 | 4 | magic `0x4D414942` |
| 4 | 2 | version `1` |
| 6 | 2 | header length `48` |
| 8 | 4 | DRM fourcc |
| 12 | 4 | width |
| 16 | 4 | height |
| 20 | 4 | stride (bytes) |
| 24 | 8 | DRM modifier |
| 32 | 8 | timestamp (ns) |
| 40 | 8 | Android surface ID |

### 3.2 DMA-BUF fd extraction

`AHardwareBuffer_getNativeHandle()` is **not declared in the public NDK header** (it is an LLNDK system API exported by `libnativewindow.so` on the device). The agent:

1. Forward-declares `native_handle_t` and `AHardwareBuffer_getNativeHandle()` in `native_handle_compat.h`
2. On a real Android device, links against `libnativewindow.so` at runtime
3. For cross-compilation testing, compiles against NDK r27c headers with the forward declaration

The agent calls `dup()` on `handle->data[0]` so the recipient gets an independent fd reference. The original fd remains owned by the buffer.

### 3.3 Buffer source modes

| Mode | Class | Real app frame? | Purpose |
|------|-------|-----------------|---------|
| `agent-owned` | `AgentOwnedBufferSource` | No | Allocates own buffer; development and loopback testing |
| `image-reader` | `ImageReaderBufferSource` | Yes (with cooperating producer) | Acquires frames via `AImageReader` + `AImage_getHardwareBuffer` |

### 3.4 Exportability reporting

The agent does **not** assume every buffer is DMA-BUF-exportable. It checks:

| Check | Failure reason |
|-------|---------------|
| `getNativeHandle()` returns NULL | `native_handle_unavailable` |
| `handle->numFds == 0` | `no_dma_buf_fd` |
| `dup()` fails | `fd_duplication_failed` |

On failure, the agent logs the reason and skips the buffer. It never silently falls back to a CPU copy.

### 3.5 Socket connection

- `SOCK_SEQPACKET` Unix-domain socket (preserves message boundaries)
- Retries connection with 500ms backoff for up to 10 attempts (host listener may not be ready)
- On send failure, attempts reconnect
- `stop()` signals graceful shutdown

## 4. Build Instructions

Cross-compile from the Linux host using NDK r27c:

```bash
NDK=/home/workspace/tools/android-ndk-r27c
CLANG=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android35-clang++
SYSROOT=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include
SRC=android/mai-android-agent/src

for f in agent_main agent_owned_buffer_source image_reader_buffer_source fd_extractor mai_protocol agent_lifecycle; do
  $CLANG -std=c++17 -O2 -Wall -Wextra -I$SYSROOT -c $SRC/$f.cpp -o $f.o
done

$CLANG -std=c++17 -O2 *.o -o mai_android_agent_arm64 \
  -llog -landroid -lmediandk -lnativewindow
```

Supported Rust-compatible Android ABIs: `aarch64-linux-android`, `arm-linux-androideabi`, `armv7-linux-androideabi`, `i686-linux-android`, `x86_64-linux-android`, `riscv64-linux-android`.

## 5. Cross-Compilation Verification

The agent was successfully cross-compiled for `aarch64-linux-android35`:

```
$ file mai_android_agent_arm64
ELF 64-bit LSB pie executable, ARM aarch64, version 1 (SYSV), dynamically linked,
interpreter /system/bin/linker64, for Android 35, built by NDK r27c (12479018)
```

## 6. Limitations

| Limitation | Reason |
|------------|--------|
| Cannot execute locally | No Android container / runtime available |
| `getNativeHandle()` not in public NDK | Forward-declared; links against `libnativewindow.so` on device |
| `libmedia` vs `libmediandk` | Agent links `-lmediandk` (NDK media stub), not `-lmedia` |
| Real app frames require `image-reader` mode | Requires a cooperating producer app routing output to the agent's `ANativeWindow` |
| Agent-owned mode is synthetic | Does not prove arbitrary application frame acquisition |

## 7. Files Changed / Created

### Created
- `android/mai-android-agent/src/agent_main.cpp`
- `android/mai-android-agent/src/buffer_source.h`
- `android/mai-android-agent/src/agent_owned_buffer_source.h`
- `android/mai-android-agent/src/agent_owned_buffer_source.cpp`
- `android/mai-android-agent/src/image_reader_buffer_source.h`
- `android/mai-android-agent/src/image_reader_buffer_source.cpp`
- `android/mai-android-agent/src/fd_extractor.h`
- `android/mai-android-agent/src/fd_extractor.cpp`
- `android/mai-android-agent/src/mai_protocol.h`
- `android/mai-android-agent/src/mai_protocol.cpp`
- `android/mai-android-agent/src/agent_lifecycle.h`
- `android/mai-android-agent/src/agent_lifecycle.cpp`
- `android/mai-android-agent/src/native_handle_compat.h`
- `android/MAI_M3_8_PHASE_3_ANDROID_AGENT.md` — this document

### No modifications to existing M3.6/M3.7 code.

## 8. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | No waydroid, lxc, adb, `/system` | Agent cannot execute |
| Missing binder/ashmem kernel modules | `modprobe` fails | Waydroid cannot run |
| No cooperating Android app | No Android runtime | Cannot acquire real app frames yet |

## 9. Next Steps

1. Write Phase 4 container communication documentation.
2. Integrate agent with existing `AndroidListener` (already implemented in M3.7).
3. Attempt deployment into an Android container when one becomes available.
4. Mark execution-dependent phases as BLOCKED BY ENVIRONMENT until a container is available.
