# MAI M3.9 Phase 1 — Android Runtime Deployment

**Status:** COMPLETE — NO EXECUTABLE ENVIRONMENT AVAILABLE  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Investigate the most reliable way to execute the existing Android agent (`android/mai-android-agent/`). Priority order per M3.9:

1. Native Linux + Waydroid
2. Compatible Linux VM
3. Android Emulator
4. Physical Android device

For each option, document kernel requirements, binder requirements, graphics access, DMA-BUF capabilities, socket communication, hardware acceleration, and limitations.

Choose one primary development environment (or document why none is viable).

## 2. Current Environment State (from Phase 0)

| Component | Status |
|-----------|--------|
| Distribution | Arch Linux (rolling) |
| Kernel | 6.18.54.1-microsoft-standard-WSL2 (WSL2) |
| Kernel headers | Present at `/lib/modules/.../build` |
| binder/ashmem modules | Not loaded; not built; building requires authorization |
| KVM | `/dev/kvm` absent |
| QEMU | Not installed |
| Java/JDK | Not installed |
| Android SDK | Not installed |
| adb/fastboot | Not installed |
| Waydroid package | Available in repo but install fails (dep 404) |
| NDK r27c | Present; agent cross-compiles for both ABIs |
| Compositor | WSLg (no `zwp_linux_dmabuf_v1`) |
| Hyprland/local compositor | None |

## 3. Option Evaluation

### Option 1: Native Linux + Waydroid

**Kernel requirements:**
- `binder_linux` kernel module — NOT loaded; headers present but module not installed
- `ashmem_linux` kernel module — NOT loaded; headers present but module not installed
- User namespaces — OK (`unshare -U` works)

**Binder requirements:**
- `/dev/binder`, `/dev/vndbinder` — absent (module not loaded)
- Waydroid uses binder for Android IPC between system services

**Graphics access:**
- WSLg Wayland display (`wayland-0`) — present but no `zwp_linux_dmabuf_v1`
- No local Hyprland/weston compositor

**DMA-BUF capabilities:**
- Kernel supports DMA-BUF, but no GPU driver to export/import
- WSLg compositor does not advertise `zwp_linux_dmabuf_v1`

**Socket communication:**
- Unix domain sockets work on the host
- Container/host socket sharing requires bind mounts or shared filesystem

**Hardware acceleration:**
- None available (no GPU driver, no KVM, no `/dev/kvm`)

**Package installation:**
- `pacman -S waydroid` fails: `pipewire-session-manager` and `pulse-native-provider` return HTTP 404

**Verdict: BLOCKED** — Multiple independent blockers:
1. binder/ashmem kernel modules not loaded (building requires authorization)
2. Waydroid package dependencies cannot be installed (HTTP 404)
3. No DMA-BUF compositor available for import validation

### Option 2: Compatible Linux VM

**Kernel requirements:**
- Guest kernel with binder, ashmem, DRM, GPU drivers
- KVM for hardware acceleration

**Current state:**
- `/dev/kvm` absent
- QEMU not installed
- virt-manager/virt-install not installed
- WSL2 does not expose KVM to guests by default

**Verdict: BLOCKED** — No KVM, no QEMU, no virtualization stack.

### Option 3: Android Emulator

**Requirements:**
- Android SDK system images
- QEMU (with or without KVM acceleration)
- Java for SDK tooling (adb, emulator)

**Current state:**
- QEMU not installed
- Java not installed
- Android SDK not installed
- No system images downloaded

**Verdict: BLOCKED** — Missing QEMU, Java, SDK, and system images. Even software-only emulation without KVM would be impractically slow for graphics testing.

### Option 4: Physical Android Device

**Requirements:**
- Physical Android device connected via USB
- adb for device communication
- Developer options and USB debugging enabled on device

**Current state:**
- No physical device
- No adb
- No fastboot

**Verdict: NOT AVAILABLE**

## 4. Primary Development Environment Selection

**No executable Android runtime environment is available.**

All four options are blocked:
| Option | Primary Blocker(s) |
|--------|-------------------|
| Native Waydroid | binder/ashmem modules not loaded; package deps HTTP 404; no DMA-BUF compositor |
| Linux VM | No KVM, no QEMU |
| Android Emulator | No QEMU, no Java, no SDK, no system images |
| Physical device | No device, no adb |

## 5. What CAN Be Done Without an Executable Environment

### 5.1 Agent Source Verification (COMPLETE in M3.8)

The Android agent source (`android/mai-android-agent/src/`) cross-compiles successfully:

| Target | Toolchain | Result |
|--------|-----------|--------|
| `aarch64-linux-android35` | NDK r27c clang 18.0.3 | PASS — ELF for Android 35 |
| `x86_64-linux-android35` | NDK r27c clang 18.0.3 | PASS — ELF for Android 35 |

### 5.2 Host Listener Verification (COMPLETE in M3.7)

The `AndroidDmabufListener` is implemented and unit-tested:

| Test | Result |
|------|--------|
| listener_accepts_and_dispatches_a_frame | PASS |
| listener_rejects_a_peer_with_the_wrong_uid | PASS |
| listener_survives_agent_reconnect | PASS |
| listener_rejects_a_datagram_without_an_fd | PASS |
| listener_closes_idle_agent_and_allows_reconnect | PASS |
| shutdown_is_idempotent_and_removes_the_socket | PASS |
| config_rejects_insecure_and_invalid_values | PASS |
| frame_age_rejects_anomalous_clock_domains | PASS |

### 5.3 Build Instructions (Reproducible)

The agent can be built on any Linux host with NDK r27c:

```bash
NDK=/home/workspace/tools/android-ndk-r27c
SYSROOT=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include
SRC=android/mai-android-agent/src

# aarch64
$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android35-clang++ \
  -std=c++17 -O2 -Wall -Wextra -I$SYSROOT \
  $SRC/agent_main.cpp $SRC/agent_owned_buffer_source.cpp \
  $SRC/image_reader_buffer_source.cpp $SRC/fd_extractor.cpp \
  $SRC/mai_protocol.cpp $SRC/agent_lifecycle.cpp \
  -o mai_android_agent_arm64 -llog -landroid -lmediandk -lnativewindow

# x86_64
$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android35-clang++ \
  -std=c++17 -O2 -Wall -Wextra -I$SYSROOT \
  $SRC/agent_main.cpp $SRC/agent_owned_buffer_source.cpp \
  $SRC/image_reader_buffer_source.cpp $SRC/fd_extractor.cpp \
  $SRC/mai_protocol.cpp $SRC/agent_lifecycle.cpp \
  -o mai_android_agent_x86_64 -llog -landroid -lmediandk -lnativewindow
```

## 6. What Requires an Executable Environment (Blocked)

| Milestone | Required | Status |
|-----------|----------|--------|
| Agent deployed to Android device/container | Android runtime | BLOCKED |
| Agent connects to host listener | Container + host socket sharing | BLOCKED |
| ImageReader receives real frames | Android app + SurfaceFlinger | BLOCKED |
| DMA-BUF fd exported from Android | `AHardwareBuffer_getNativeHandle()` on device | BLOCKED |
| FD transferred via SCM_RIGHTS | Container/host socket | BLOCKED (unit-tested with synthetic fds only) |
| Wayland imports DMA-BUF | `zwp_linux_dmabuf_v1` compositor | BLOCKED |
| First Android frame presented | Full pipeline + display | BLOCKED |

## 7. Files Changed / Created

- `android/MAI_M3_9_PHASE_1_RUNTIME.md` — this document

No source code changes in this phase.

## 8. Next Steps

1. Write Phase 2 (Agent Build and Deployment) — document reproducible build and deployment prerequisites.
2. Write Phase 3 (Android Graphics Test Application) — design a cooperating producer app.
3. Write Phases 4-9 — document what would be validated when an environment becomes available.
4. Maintain status: PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED.
