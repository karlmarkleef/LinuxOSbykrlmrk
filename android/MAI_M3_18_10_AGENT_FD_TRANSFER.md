# MAI M3.18.10 — Android Agent, FD Transfer and Graphics

**Status:** SOURCE EXISTS — CROSS-COMPILED — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**VM:** `marklinux-main` — Boots normally, SSH connectivity not verified

---

## 1. Android Agent Source Code Status

The Android agent consists of 13 C/C++ source files:

| File | Purpose | Status |
|------|---------|--------|
| agent_main.cpp | Entry point, CLI parsing | SOURCE EXISTS |
| agent_owned_buffer_source.cpp | AHardwareBuffer allocation source | SOURCE EXISTS |
| image_reader_buffer_source.cpp | AImageReader frame source | SOURCE EXISTS |
| fd_extractor.cpp | DMA-BUF fd extraction | SOURCE EXISTS |
| mai_protocol.cpp | 48-byte header encoding, SCM_RIGHTS send | SOURCE EXISTS |
| agent_lifecycle.cpp | Socket connection, acquisition loop | SOURCE EXISTS |
| buffer_source.h | BufferFrame struct, BufferSource class | SOURCE EXISTS |
| agent_owned_buffer_source.h | AgentOwnedBufferSource class | SOURCE EXISTS |
| agent_lifecycle.h | AgentLifecycle class | SOURCE EXISTS |
| fd_extractor.h | FdExtractionResult struct | SOURCE EXISTS |
| mai_protocol.h | Protocol constants, encode/send functions | SOURCE EXISTS |
| native_handle_compat.h | native_handle_t forward declaration | SOURCE EXISTS |

---

## 2. Cross-Compilation Status

| Target | Toolchain | Status |
|--------|-----------|--------|
| aarch64-linux-android35 | NDK r27c clang++ | Compiles and links |
| x86_64-linux-android35 | NDK r27c clang++ | Compiles and links |

Binary verification:
```
ELF 64-bit LSB pie executable, ARM aarch64, version 1 (SYSV),
dynamically linked, interpreter /system/bin/linker64, for Android 35

ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV),
dynamically linked, interpreter /system/bin/linker64, for Android 35
```

---

## 3. Deployment Model

| Approach | Feasibility | Notes |
|----------|-------------|-------|
| Run Android agent inside Waydroid container | POSSIBLE | Requires Waydroid running |
| Linux-native host companion | POSSIBLE | Communicates via Unix socket |
| Hybrid (Android + Linux components) | POSSIBLE | Agent in container, listener on host |

**Selected:** Hybrid approach — Android agent runs inside container, MAI host listener runs on Linux host. They communicate via Unix domain socket with SCM_RIGHTS fd transfer.

---

## 4. IPC Architecture

### MAI SOCK_SEQPACKET IPC (Implemented)

| Feature | Implementation | Status |
|---------|---------------|--------|
| Socket type | AF_UNIX, SOCK_SEQPACKET | IMPLEMENTED |
| Authentication | SO_PEERCRED (UID/GID) | IMPLEMENTED |
| FD transfer | SCM_RIGHTS | IMPLEMENTED |
| Protocol | 48-byte MAI header + 1 fd | IMPLEMENTED |
| Bounded queue | mpsc::sync_channel | IMPLEMENTED |
| Dispatch timeout | Configurable | IMPLEMENTED |

### FD Transfer Validation (Source Level / Unit Tested)

| Test | Status |
|------|--------|
| Single fd transfer via SCM_RIGHTS | UNIT TESTED (android_dmabuf.rs) |
| Multiple fds rejection | UNIT TESTED |
| Missing fd rejection | UNIT TESTED |
| UID mismatch rejection | UNIT TESTED |
| Peer close detection | UNIT TESTED |
| Idle vs peer-close distinction | UNIT TESTED |

---

## 5. Graphics Pipeline Components

| Component | Source Code | Runtime Status |
|-----------|-------------|----------------|
| Android DMA-BUF protocol | `android_dmabuf.rs` | IMPLEMENTED |
| Host socket listener | `android_listener.rs` | IMPLEMENTED |
| DMA-BUF import (zwp_linux_dmabuf_v1) | `wayland_connection.rs`, `wayland_surface.rs` | IMPLEMENTED |
| Wayland surface lifecycle | `wayland_surface.rs` | IMPLEMENTED |
| Hyprland IPC | `hyprland_ipc.rs` | IMPLEMENTED |
| Window manager | `window_manager.rs` | IMPLEMENTED |
| Graphics service | `service.rs` | IMPLEMENTED |

---

## 6. VMware Graphics Limitations

| Limitation | Impact |
|------------|--------|
| No NVIDIA RTX 2060 SUPER passthrough | Cannot test NVIDIA DMA-BUF |
| VMware SVGA virtual graphics only | Software rendering |
| No `zwp_linux_dmabuf_v1` in WSLg | Cannot test DMA-BUF import in WSL |
| No direct GPU access | Zero-copy rendering not possible |

---

## 7. Files Created

- `android/MAI_M3_18_10_AGENT_FD_TRANSFER.md` — this document

No source code changes.