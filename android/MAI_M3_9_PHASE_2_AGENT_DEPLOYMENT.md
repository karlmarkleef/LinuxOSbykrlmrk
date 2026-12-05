# MAI M3.9 Phase 2 — Agent Build and Deployment

**Status:** COMPLETE — BUILD VERIFIED, DEPLOYMENT BLOCKED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Use the existing Android agent source at `android/mai-android-agent/` (13 C++ source files from M3.8). Verify:

- Build configuration
- NDK compatibility
- ABI compatibility
- Android API compatibility
- Native library dependencies
- Agent startup
- Agent shutdown
- Socket configuration
- Error handling

Build both architectures where applicable (ARM64, x86_64). Create reproducible build instructions. Deploy the agent into the selected Android environment.

**Critical:** Cross-compilation is NOT equivalent to successful deployment. The agent cannot execute without an Android runtime (see Phase 0/1).

## 2. Agent Source Inventory

All files under `android/mai-android-agent/src/`:

| File | Lines | Purpose |
|------|-------|---------|
| `agent_main.cpp` | ~90 | Entry point, argument parsing, source selection |
| `buffer_source.h` | ~50 | Abstract `BufferSource` interface + `BufferFrame` struct |
| `agent_owned_buffer_source.h` | ~30 | Header for agent-owned buffer source |
| `agent_owned_buffer_source.cpp` | ~100 | `AHardwareBuffer_allocate`-based source (dev/loopback) |
| `image_reader_buffer_source.h` | ~35 | Header for ImageReader buffer source |
| `image_reader_buffer_source.cpp` | ~120 | `AImageReader`-based source (real frames from producer) |
| `fd_extractor.h` | ~25 | DMA-BUF fd extraction from `native_handle_t` |
| `fd_extractor.cpp` | ~60 | FD extraction implementation |
| `mai_protocol.h` | ~25 | 48-byte MAI header encode + `SCM_RIGHTS` send declarations |
| `mai_protocol.cpp` | ~70 | Protocol implementation |
| `agent_lifecycle.h` | ~35 | Socket connect/reconnect/shutdown declarations |
| `agent_lifecycle.cpp` | ~100 | Main acquisition loop |
| `native_handle_compat.h` | ~25 | Forward declarations (not in public NDK header) |

## 3. Build Verification

### 3.1 Toolchain

| Component | Version | Path |
|-----------|---------|------|
| NDK | r27c (27.2.12479018) | `/home/workspace/tools/android-ndk-r27c` |
| Clang | 18.0.3 | NDK toolchain |
| Sysroot API | Android 35 | NDK sysroot |

### 3.2 Compilation Results

Both ABIs compile and link successfully:

| Target | Command | Output | Result |
|--------|---------|--------|--------|
| `aarch64-linux-android35` | `aarch64-linux-android35-clang++` | `mai_android_agent_arm64` | PASS |
| `x86_64-linux-android35` | `x86_64-linux-android35-clang++` | `mai_android_agent_x86_64` | PASS |

File output:
```
ELF 64-bit LSB pie executable, ARM aarch64, version 1 (SYSV), dynamically linked,
interpreter /system/bin/linker64, for Android 35, built by NDK r27c
```

```
ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), dynamically linked,
interpreter /system/bin/linker64, for Android 35, built by NDK r27c
```

### 3.3 Warnings

Only one benign warning (mismatched struct/class forward declaration in `mai_protocol.h`, does not affect linking on Linux/Android ELF ABI). No errors.

### 3.4 Native Library Dependencies

| Library | NDK symbol | Usage |
|---------|-----------|-------|
| `-llog` | `liblog.so` | Android logging (`__android_log_print`) |
| `-landroid` | `libandroid.so` | `AHardwareBuffer_*` NDK API |
| `-lmediandk` | `libmediandk.so` | `AImageReader_*`, `AImage_*`, `AMEDIA_OK` |
| `-lnativewindow` | `libnativewindow.so` | `AHardwareBuffer_getNativeHandle()` (LLNDK system API) |

**Important:** `AHardwareBuffer_getNativeHandle()` is NOT declared in the public NDK header `android/hardware_buffer.h`. It is an LLNDK system API exported by `libnativewindow.so` on the device. The agent forward-declares it in `native_handle_compat.h` and links against `libnativewindow.so` at runtime.

## 5. Reproducible Build Instructions

### 5.1 Prerequisites

- Linux host with NDK r27c extracted
- `ANDROID_NDK_ROOT` pointing to NDK directory (or hardcoded path)

### 5.2 Build Script

```bash
#!/bin/bash
set -e

NDK="${ANDROID_NDK_ROOT:-/home/workspace/tools/android-ndk-r27c}"
CLANG_AARCH64="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android35-clang++"
CLANG_X86_64="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android35-clang++"
SYSROOT="$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include"
SRC="android/mai-android-agent/src"
OUT="android/mai-android-agent/build"

mkdir -p "$OUT"

echo "=== Building aarch64-linux-android35 ==="
cd /tmp
rm -f *.o mai_android_agent_arm64
for f in agent_main agent_owned_buffer_source image_reader_buffer_source fd_extractor mai_protocol agent_lifecycle; do
  "$CLANG_AARCH64" -std=c++17 -O2 -Wall -Wextra -I"$SYSROOT" -c "$SRC/$f.cpp" -o "${f}_arm64.o"
done
"$CLANG_AARCH64" -std=c++17 -O2 *_arm64.o -o "$OUT/mai_android_agent_arm64" \
  -llog -landroid -lmediandk -lnativewindow

echo "=== Building x86_64-linux-android35 ==="
cd /tmp
rm -f *.o mai_android_agent_x86_64
for f in agent_main agent_owned_buffer_source image_reader_buffer_source fd_extractor mai_protocol agent_lifecycle; do
  "$CLANG_X86_64" -std=c++17 -O2 -Wall -Wextra -I"$SYSROOT" -c "$SRC/$f.cpp" -o "${f}_x86.o"
done
"$CLANG_X86_64" -std=c++17 -O2 *_x86.o -o "$OUT/mai_android_agent_x86_64" \
  -llog -landroid -lmediandk -lnativewindow

echo "=== Build complete ==="
ls -la "$OUT/"
file "$OUT"/*
```

### 5.3 Build Output

```
android/mai-android-agent/build/
  mai_android_agent_arm64   # ELF 64-bit LSB, ARM aarch64, Android 35
  mai_android_agent_x86_64  # ELF 64-bit LSB, x86-64, Android 35
```

## 6. Agent Startup and Shutdown

### 6.1 Startup Sequence

1. `main()` parses command-line arguments:
   - `--socket PATH` — Unix socket path to connect to MAI host listener
   - `--surface-id ID` — Android surface ID (default: 1)
   - `--width W` — Buffer width in pixels (default: 640)
   - `--height H` — Buffer height in pixels (default: 480)
   - `--image-reader` — Use ImageReader source (requires cooperating producer)
   - Default source: `AgentOwnedBufferSource` (allocates own buffer)

2. `AgentLifecycle::init()` stores configuration.

3. `BufferSource::initialize()`:
   - Agent-owned mode: `AHardwareBuffer_allocate()` with `AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM`
   - ImageReader mode: `AImageReader_newWithUsage()` with `AIMAGE_FORMAT_RGBA_8888`

4. `AgentLifecycle::run()`:
   - `connect_socket()` — connects to host Unix socket with retry (500ms backoff, 10 attempts)
   - Enters acquisition loop: acquire buffer → extract DMA-BUF fd → send via `SCM_RIGHTS` → release buffer

### 6.2 Shutdown Sequence

1. `stop()` sets `running_ = false` (thread-safe atomic).
2. `run()` exits the acquisition loop.
3. `close_socket()` closes the Unix socket fd.
4. `BufferSource` destructor releases `AHardwareBuffer` / `AImageReader` / `AImage`.
5. `AgentLifecycle::~AgentLifecycle()` calls `stop()` and `close_socket()`.

## 7. Socket Configuration

| Parameter | Default | Description |
|-----------|---------|-------------|
| Socket path | `/tmp/mai-android-dmabuf.sock` | Override with `--socket` |
| Socket type | `SOCK_SEQPACKET` | Preserves message boundaries |
| Socket flags | `SOCK_CLOEXEC` | Not inherited across exec |
| Connect retries | 10 attempts | 500ms backoff between attempts |
| Connect errors retried | `ECONNREFUSED`, `ENOENT` | Host listener not yet ready |

## 8. Error Handling

| Error | Agent behavior |
|-------|---------------|
| `AHardwareBuffer_allocate` fails | Log error, `initialize()` returns false, agent exits |
| `AImageReader_newWithUsage` fails | Log error, `initialize()` returns false, agent exits |
| `AHardwareBuffer_getNativeHandle` returns NULL | `export_error = "native_handle_unavailable"`, buffer skipped |
| `handle->numFds == 0` | `export_error = "no_dma_buf_fd"`, buffer skipped |
| `dup()` fails | `export_error = "fd_duplication_failed"`, buffer skipped |
| `sendmsg` fails | Log error, attempt reconnect; if reconnect fails, exit with code 1 |
| Connection refused | Retry with backoff (up to 10 attempts) |
| Host listener not ready | Retry until timeout or success |

**No silent CPU-copy fallback:** If a buffer cannot be exported as DMA-BUF, the agent reports the precise reason and skips the buffer.

## 8. Deployment Prerequisites (Blocked)

The agent **cannot be deployed** without an Android runtime environment:

| Prerequisite | Status | Blocker |
|-------------|--------|---------|
| Android device/container | Not available | No Waydroid, no VM, no physical device |
| binder kernel module | Not loaded | Building requires authorization |
| ashmem kernel module | Not loaded | Building requires authorization |
| `/dev/binder` device | Absent | Module not loaded |
| `/system`, `/vendor` rootfs | Absent | No Android userspace |
| SurfaceFlinger | Absent | No Android system service |
| adb | Not installed | Cannot push/pull files |
| `libnativewindow.so` | Device-only | Present on Android, not on host |

## 9. Deployment Steps (When Environment Available)

1. Build the agent for the target ABI (aarch64 for most Android devices, x86_64 for emulator).
2. Push the binary to the Android device/container (via adb or container copy).
3. Ensure the host `AndroidDmabufListener` is running and the socket path is accessible from the container.
4. Configure `expected_uid` in the listener to match the host-mapped UID of the agent process.
5. Launch the agent: `./mai_android_agent --socket <socket-path> --surface-id 1 --width 640 --height 480`
6. For real app frames, use `--image-reader` and configure a cooperating producer to render into the agent's `ANativeWindow`.

## 10. Files Changed / Created

- `android/MAI_M3_9_PHASE_2_AGENT_DEPLOYMENT.md` — this document

No source code changes in this phase.

## 11. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android runtime | No Waydroid, no VM, no physical device | Agent cannot execute |
| binder/ashmem not loaded | `modprobe` fails | Waydroid cannot run |
| Waydroid deps HTTP 404 | Package install fails | Waydroid cannot be installed |
| No adb | `which adb` not found | Cannot deploy binary to device |

## 12. Next Steps

1. Write Phase 3 (Android Graphics Test Application) — design a cooperating producer.
2. Write Phases 4-9 — document validation steps for when an environment becomes available.
3. Maintain status: PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED.
