# MAI M3.9 Phase 5 — Cross-Container FD Transfer

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Connect the real Android agent to the existing M3.7 Rust `AndroidDmabufListener`. Verify the complete cross-container FD transfer path.

## 2. Existing Host Listener (M3.7)

`android/mai-graphics-bridge/src/android_listener.rs` provides:

| Feature | Implementation |
|---------|---------------|
| Socket type | `SOCK_SEQPACKET` (message boundaries preserved) |
| Peer verification | `SO_PEERCRED` UID (+ optional GID) at accept time |
| FD handling | `OwnedFd` wraps received fd immediately |
| FD validation | Exactly one fd required; zero or multiple rejected |
| Error paths | Every installed fd closed on all error paths |
| Routing | `GraphicsServiceConsumer` → `GraphicsService::present_dmabuf()` |
| Timeout | `dispatch_timeout` (default 5s) per frame |
| Idle timeout | `idle_timeout` (default 10s) per connection |
| Reconnect | One agent at a time; new connections accepted after close |
| Graceful shutdown | `shutdown()` + `wait()`; socket file removed on `Drop` |
| Metrics | `AndroidListenerMetrics` (connections, frames, latency) |

## 3. Cross-Container Communication Considerations

### 3.1 Socket Path Visibility

The Unix socket file must be accessible from both the Android container and the Linux host:

| Mechanism | Description | Status |
|-----------|-------------|--------|
| Bind mount | Host path mounted into container | Requires container config |
| 9p/virtiofs | Shared filesystem | Requires container support |
| Same rootfs | Container shares host rootfs | Only if container uses host rootfs |

**Blocked:** No container available to test any mechanism.

### 3.2 UID/GID Mapping Across Container Boundary

**Critical security requirement:** Do not assume Android container UID equals Linux host UID.

Android apps run under `u0_a*` UIDs (typically `10000+`) inside the container's user namespace. Across a user namespace boundary, the host sees a **mapped** UID.

`SO_PEERCRED` returns credentials as seen by the host kernel:
- `pid` — process ID as seen by host
- `uid` — effective user ID (host-mapped)
- `gid` — effective group ID (host-mapped)

The listener must be configured with the **host-mapped** UID of the agent process, NOT the container-internal UID.

### 3.3 SO_PEERCRED Behavior

- Kernel-provided, unforgeable
- Checked before any data is received
- Mismatched connections rejected before fd transfer

### 3.4 SCM_RIGHTS Transfer

The agent sends exactly one fd per datagram via `SCM_RIGHTS`. The host:

1. Receives fd with `MSG_CMSG_CLOEXEC`
2. Wraps in `OwnedFd` immediately
3. Validates exactly one fd
4. Transfers ownership into `AndroidSurface`

## 5. FD Ownership Chain

```
Agent                    Host
─────                    ────
dup(handle->data[0]) ───► OwnedFd (received)
                          │
                          │ GraphicsService::present_dmabuf()
                          ▼
                    AndroidSurface (owns fd)
                          │
                          │ WaylandSurface borrows fd for import
                          ▼
                    zwp_linux_buffer_params_v1::add(fd)
                          │
                          │ wl_buffer.release → fd close
                          ▼
                    AndroidSurface::Drop closes fd
```

- **No double-close:** `OwnedFd` ensures single ownership
- **No fd leaks:** Every error path closes installed fds
- **No premature close:** `AndroidSurface::Drop` closes fd only when surface destroyed

## 6. Verification Checklist

| # | Check | Method | Expected Result |
|---|-------|--------|-----------------|
| 1 | Socket visibility | Agent connects to host socket | Connection established |
| 2 | UID/GID mapping | `SO_PEERCRED` reports host-mapped UID | Matches `expected_uid` |
| 3 | SO_PEERCRED rejection | Connect with wrong UID | Connection rejected |
| 4 | SCM_RIGHTS transfer | Agent sends fd + header | Host receives valid fd |
| 5 | FD validity | `fcntl(F_GETFD)` on received fd | Succeeds (fd is open) |
| 6 | FD refers to intended allocation | Compare fd inode/device with source | Matches DMA-BUF allocation |
| 7 | Multiple FD handling | Agent sends 2+ fds | Host rejects datagram |
| 8 | Missing FD handling | Agent sends header without fd | Host rejects datagram |
| 9 | Reconnection | Agent disconnects and reconnects | New connection accepted |
| 10 | Timeout | Idle agent exceeds `idle_timeout` | Connection closed |
| 11 | Buffer ownership | `AndroidSurface::Drop` closes fd | fd closed after surface destroy |
| 12 | Graceful shutdown | `listener.shutdown()` + `wait()` | Threads joined, socket removed |

## 7. Verification Method: FD Identity

To verify the received fd refers to the intended graphics allocation (not just any valid fd):

1. On the agent side, `fstat()` the DMA-BUF fd before sending: record `(st_dev, st_ino)`
2. On the host side, `fstat()` the received fd: compare `(st_dev, st_ino)`
3. Match confirms the same kernel object (same DMA-BUF buffer)

## 8. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | Phase 0/1 blocked | Cannot test cross-container transfer |
| No socket sharing mechanism | No container filesystem to mount | Cannot configure socket path |
| Unknown UID mapping | No container to inspect | Cannot configure `expected_uid` |
| No real DMA-BUF fd | No Android buffer source | Cannot test FD identity |

## 9. Files Changed / Created

- `android/MAI_M3_9_PHASE_5_FD_TRANSFER.md` — this document

No source code changes in this phase.

## 10. Next Steps

When an Android container is available:

1. Configure socket path visible to both container and host
2. Determine host-mapped UID of agent process
3. Configure listener with `expected_uid`
4. Deploy agent, connect, send frames
5. Verify FD identity via `fstat()` comparison
6. Test reconnection, timeouts, shutdown
