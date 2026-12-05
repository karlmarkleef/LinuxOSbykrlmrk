# MAI M3.16.7 — Android Agent and FD Transfer

**Status:** SOURCE EXISTS — CROSS-COMPILED — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**Dependency:** Android container not running (see M3.16.3)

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
| buffer_source.h | Buffer source abstraction | SOURCE EXISTS |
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
dynamically linked, interpreter /system/bin/linker64, for Android 35,
built by NDK r27c (12479018), not stripped

ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV),
dynamically linked, interpreter /system/bin/linker64, for Android 35,
built by NDK r27c (12479018), not stripped
```

---

## 3. Deployment Model Analysis

| Approach | Feasibility | Notes |
|----------|-------------|-------|
| Run Android agent inside Waydroid container | POSSIBLE | Requires Waydroid running |
| Linux-native host companion | POSSIBLE | Communicates via Unix socket |
| Hybrid (Android + Linux components) | POSSIBLE | Agent in container, listener on host |

**Selected:** Hybrid approach — Android agent runs inside container, MAI host listener runs on Linux host. They communicate via Unix domain socket with SCM_RIGHTS fd transfer.

---

## 4. IPC Architecture

### 4.1 MAI SOCK_SEQPACKET IPC (Implemented)

| Feature | Implementation | Status |
|---------|---------------|--------|
| Socket type | AF_UNIX, SOCK_SEQPACKET | IMPLEMENTED |
| Authentication | SO_PEERCRED (UID/GID) | IMPLEMENTED |
| FD transfer | SCM_RIGHTS | IMPLEMENTED |
| Protocol | 48-byte MAI header + 1 fd | IMPLEMENTED |
| Bounded queue | mpsc::sync_channel | IMPLEMENTED |
| Dispatch timeout | Configurable | IMPLEMENTED |

### 4.2 Android Binder IPC (Not Available)

| Feature | Status |
|---------|--------|
| /dev/binder | NOT AVAILABLE (kernel module not loaded) |
| Binder transactions | NOT TESTED |
| Service discovery | NOT TESTED |

---

## 5. FD Transfer Validation (Source Level)

| Test | Status |
|------|--------|
| Single fd transfer via SCM_RIGHTS | UNIT TESTED (android_dmabuf.rs) |
| Multiple fds rejection | UNIT TESTED |
| Missing fd rejection | UNIT TESTED |
| UID mismatch rejection | UNIT TESTED |
| Peer close detection | UNIT TESTED |
| Idle vs peer-close distinction | UNIT TESTED |

---

## 6. DMA-BUF Transfer (Not Runtime Tested)

| Component | Status |
|-----------|--------|
| AHardwareBuffer allocation | SOURCE EXISTS (AgentOwnedBufferSource) |
| AHardwareBuffer_getNativeHandle() | FORWARD-DECLARED (LLNDK API) |
| DMA-BUF fd dup | SOURCE EXISTS |
| SCM_RIGHTS send | SOURCE EXISTS (mai_protocol.cpp) |
| DMA-BUF import (zwp_linux_dmabuf_v1) | SOURCE EXISTS (host side) |
| Real DMA-BUF from Android app | NOT TESTED (no container) |

---

## 7. Files Created

- `android/MAI_M3_16_7_ANDROID_AGENT_FD_TRANSFER.md` — this document

No source code changes.