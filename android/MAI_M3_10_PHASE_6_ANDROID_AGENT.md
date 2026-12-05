# MAI M3.10 Phase 6 — MAI Android Agent Deployment

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the deployment of the existing MAI Android Agent source (from M3.8) into the Waydroid container. It covers build verification, binary architecture, Android API compatibility, dependencies, deployment, launch, and testing.

No agent deployment was performed during this phase — no Android runtime is available yet.

## 2. Agent Source Inventory

All 13 files under `android/mai-android-agent/src/`:

| File | Purpose |
|------|---------|
| `agent_main.cpp` | Entry point, argument parsing |
| `buffer_source.h` | Abstract `BufferSource` interface + `BufferFrame` |
| `agent_owned_buffer_source.{h,cpp}` | `AHardwareBuffer_allocate`-based source |
| `image_reader_buffer_source.{h,cpp}` | `AImageReader`-based source |
| `fd_extractor.{h,cpp}` | DMA-BUF fd extraction from `native_handle_t` |
| `mai_protocol.{h,cpp}` | 48-byte MAI header encode + `SCM_RIGHTS` send |
| `agent_lifecycle.{h,cpp}` | Socket connect/reconnect/shutdown |
| `native_handle_compat.h` | Forward declarations for `native_handle_t` |

## 3. Build Verification (Already Complete in M3.8)

| Target | Toolchain | Result |
|--------|-----------|--------|
| `aarch64-linux-android35` | NDK r27c clang 18.0.3 | PASS |
| `x86_64-linux-android35` | NDK r27c clang 18.0.3 | PASS |

## 3.1 Build Command (Reproducible)

```bash
NDK=/home/workspace/tools/android-ndk-r27c
SYSROOT=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include
SRC=android/mai-android-agent/src

# aarch64 (for ARM64 Android devices)
$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android35-clang++ \
  -std=c++17 -O2 -Wall -Wextra -I$SYSROOT \
  $SRC/agent_main.cpp $SRC/agent_owned_buffer_source.cpp \
  $SRC/image_reader_buffer_source.cpp $SRC/fd_extractor.cpp \
  $SRC/mai_protocol.cpp $SRC/agent_lifecycle.cpp \
  -o mai_android_agent_arm64 -llog -landroid -lmediandk -lnativewindow

# x86_64 (for x86_64 Android emulator/container)
$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android35-clang++ \
  -std=c++17 -O2 -Wall -Wextra -I$SYSROOT \
  $SRC/agent_main.cpp $SRC/agent_owned_buffer_source.cpp \
  $SRC/image_reader_buffer_source.cpp $SRC/fd_extractor.cpp \
  $SRC/mai_protocol.cpp $SRC/agent_lifecycle.cpp \
  -o mai_android_agent_x86_64 -llog -landroid -lmediandk -lnativewindow
```

## 4. `AHardwareBuffer_getNativeHandle()` Availability Analysis

### 3.1 Critical Finding

`AHardwareBuffer_getNativeHandle()` is **NOT declared in the public NDK header** `android/hardware_buffer.h`. It is an LLNDK system API exported by `libnativewindow.so` on Android devices.

### 3.2 Verification Required on Target Device

Before deploying, the following must be verified on the actual Android runtime:

| Check | Method | Expected |
|-------|--------|----------|
| Symbol exists | `nm -D /system/lib64/libnativewindow.so \| grep getNativeHandle` | Symbol present |
| Symbol exports | `readelf --dyn-syms /system/lib64/libnativewindow.so \| grep getNativeHandle` | Exported symbol |
| Header declaration | Check device's `/system/include/android/hardware_buffer.h` | May or may not be present |
| Function works | Call `AHardwareBuffer_getNativeHandle()` on allocated buffer | Returns non-NULL `native_handle_t*` |

### 3.3 Fallback if `getNativeHandle()` Unavailable

If `AHardwareBuffer_getNativeHandle()` is not available on the target:

| Alternative | Description | Feasibility |
|-------------|-------------|-------------|
| `AHardwareBuffer_sendHandleToUnixSocket` | Public NDK API, sends flattened GraphicBuffer + all fds | Does NOT match MAI protocol (multiple fds, GB01 magic) |
| `AImage_getHardwareBuffer` | Public NDK API (API 26+) | Returns `AHardwareBuffer*`, still need `getNativeHandle()` |
| Private symbol lookup | `dlopen("libnativewindow.so")` + `dlsym` | Works but uses private interface |
| Gralloc direct | Direct gralloc HAL access | Highly device-specific, not portable |

**Recommendation:** Use `dlopen`/`dlsym` to resolve `AHardwareBuffer_getNativeHandle()` at runtime from `libnativewindow.so`, with a compatibility analysis documented.

## 5. Deployment Steps

### 5.1 Build for Target ABI

Waydroid typically runs on x86_64. Build the x86_64 binary:

```bash
NDK=/home/workspace/tools/android-ndk-r27c
$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android35-clang++ \
  -std=c++17 -O2 -Wall -Wextra \
  -I$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include \
  android/mai-android-agent/src/*.cpp \
  -o mai_android_agent_x86_64 -llog -landroid -lmediandk -lnativewindow
```

### 5.2 Deploy to Waydroid Container

```bash
# Push binary to container
adb push mai_android_agent_x86_64 /data/local/tmp/

# Make executable
adb shell chmod +x /data/local/tmp/mai_android_agent_x86_64

# Verify architecture
adb shell file /data/local/tmp/mai_android_agent_x86_64
```

### 5.3 Launch Agent

```bash
# Start host listener first (on Linux host)
# Start agent in container
adb shell /data/local/tmp/mai_android_agent_x86_64 \
  --socket /run/mai/android-dmabuf.sock \
  --surface-id 1 \
  --width 640 \
  --height 480 \
  --image-reader
```

## 6. Agent Startup and Shutdown Testing

| Test | Procedure | Expected Result |
|------|-----------|-----------------|
| Startup | Launch agent, connect to host listener | Agent connects, logs "connected to socket" |
| Buffer acquisition | Agent acquires buffer via ImageReader or agent-owned | `AImageReader_acquireNextImage` succeeds |
| FD extraction | Agent extracts DMA-BUF fd from native_handle | `handle->numFds >= 1`, `dup()` succeeds |
| FD transfer | Agent sends header + fd via SCM_RIGHTS | Host receives frame |
| Shutdown | Send SIGTERM to agent | Agent closes socket, releases buffers, exits cleanly |
| Reconnect | Restart agent after shutdown | Agent reconnects to host listener |

## 6. Dependencies on Target Device

| Library | Provided by | Required |
|-----------|-------------|----------|
| liblog.so | Android system | Yes |
| libandroid.so | Android system | Yes (AHardwareBuffer_*) |
| libmediandk.so | Android system | Yes (AImageReader_*, AImage_*) |
| libnativewindow.so | Android system | Yes (AHardwareBuffer_getNativeHandle) |

All are system libraries present on any Android device. No additional APK installation required.

## 7. Blockers

| Blocker | Evidence | Impact |
|-----------|----------|--------|
| No Waydroid container | Phase 5 blocked | Cannot deploy agent |
| No adb | Not installed | Cannot push binary to device |
| `getNativeHandle()` not public | Forward-declared only | May require dlsym on target |
| Unknown target ABI | Waydroid may be x86_64 or arm64 | Build both, verify at runtime |

## 8. Files Created

- `android/MAI_M3_10_PHASE_6_ANDROID_AGENT.md` — this document

No source code changes in this phase.

## 9. Next Steps

1. Present Phases 0-6 to the user for approval.
2. Upon approval, proceed with Linux installation and Waydroid deployment.
3. Build agent for target ABI.
4. Deploy agent into Waydroid container.
5. Launch agent and verify startup/shutdown/reconnect.
6. Proceed to Phase 7 (Real Cross-Container FD Transfer).
