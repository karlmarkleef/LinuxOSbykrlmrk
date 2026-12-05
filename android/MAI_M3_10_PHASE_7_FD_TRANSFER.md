# MAI M3.10 Phase 7 — Real Cross-Container FD Transfer

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the real cross-container FD transfer test between the MAI Android Agent (running in Waydroid) and the existing Rust `AndroidDmabufListener` (from M3.7).

No cross-container FD transfer was performed during this phase — no Android runtime is available yet.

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

## 3. Cross-Container Communication Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                    WAYDROID CONTAINER                           │
│  ┌─────────────┐    SCM_RIGHTS + 48-byte header    ┌───────────┐│
│  │ Android App │ ─────────────────────────────────►│  Agent    ││
│  │ (producer)  │    via AImageReader window        │ (C++/NDK) ││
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

## 4. Socket Path Configuration

### 4.1 Socket Path Options

| Option | Path | Container Access | Host Access |
|--------|------|-----------------|-------------|
| /tmp | /tmp/mai-android-dmabuf.sock | Via bind mount | Direct |
| /run | /run/mai/android-dmabuf.sock | Via bind mount | Direct |
| /var/run | /var/run/mai/android-dmabuf.sock | Via bind mount | Direct |
| Waydroid shared | /var/lib/waydroid/mai-android-dmabuf.sock | Direct | Via bind mount |

**Recommended:** `/run/mai/android-dmabuf.sock` with bind mount from host to container.

### 4.2 Waydroid Socket Sharing

Waydroid containers use LXC namespaces. To share a Unix socket:

1. Create socket on host at `/run/mai/android-dmabuf.sock`
2. Bind-mount `/run/mai` into the Waydroid container
3. Agent connects from container to the same socket path

Alternatively, use `waydroid exec` to run the agent with namespace sharing.

## 5. UID/GID Mapping Across Container Boundary

### 5.1 Critical Security Requirement

**Do not assume Android container UID equals Linux host UID.**

Android apps run under `u0_a*` UIDs (typically `10000+`) inside the container's user namespace. Across a user namespace boundary, the host sees a **mapped** UID.

`SO_PEERCRED` returns credentials as seen by the host kernel:
- `pid` — process ID as seen by host
- `uid` — effective user ID (host-mapped)
- `gid` — effective group ID (host-mapped)

The listener must be configured with the **host-mapped** UID of the agent process.

### 5.2 Determining Host-Mapped UID

| Method | Command |
|--------|---------|
| Container UID map | `cat /proc/<agent_pid>/uid_map` (inside container) |
| Host UID map | `cat /proc/<agent_pid>/uid_map` (on host, if visible) |
| Waydroid session user | Typically `u0_a*` (10000+) |

### 5.3 Listener Configuration

```rust
let config = AndroidDmabufListenerConfig {
    socket_path: "/run/mai/android-dmabuf.sock".into(),
    expected_uid: <host-mapped UID of agent>,  // NOT container-internal UID
    expected_gid: None,
    socket_mode: 0o600,
    ...
};
```

## 6. FD Transfer Verification Checklist

| # | Check | Method | Expected Result |
|---|-------|--------|-----------------|
| 1 | Socket visibility | Agent connects to host socket | Connection established |
| 2 | UID/GID mapping | `SO_PEERCRED` reports host-mapped UID | Matches `expected_uid` |
| 3 | SO_PEERCRED rejection | Connect with wrong UID | Connection rejected |
| 4 | SCM_RIGHTS transfer | Agent sends fd + header | Host receives valid fd |
| 5 | FD validity | `fcntl(F_GETFD)` on received fd | Succeeds (fd is open) |
| 6 | FD refers to intended allocation | `fstat()` comparison (dev+ino) | Matches DMA-BUF allocation |
| 7 | Multiple FD handling | Agent sends 2+ fds | Host rejects datagram |
| 8 | Missing FD handling | Agent sends header without fd | Host rejects datagram |
| 9 | Reconnection | Agent disconnects and reconnects | New connection accepted |
| 10 | Timeout | Idle agent exceeds `idle_timeout` | Connection closed |
| 11 | Buffer ownership | `AndroidSurface::Drop` closes fd | fd closed after surface destroy |
| 12 | Graceful shutdown | `listener.shutdown()` + `wait()` | Threads joined, socket removed |

## 7. FD Identity Verification

To verify the received fd refers to the intended graphics allocation (not just any valid fd):

1. **Agent side:** `fstat()` the DMA-BUF fd before sending: record `(st_dev, st_ino, st_size)`
2. **Host side:** `fstat()` the received fd: compare `(st_dev, st_ino, st_size)`
3. **Match:** Same kernel object → same DMA-BUF buffer

### 7.1 Expected fstat Output for DMA-BUF fd

```
Device: 0,0 (or device major:minor of drm device)
Inode: <unique inode number>
Size: 0 (DMA-BUF fds typically report 0 size)
```

## 8. Metrics Validation

After successful transfer, verify `AndroidListenerMetrics`:

| Metric | Expected Value |
|--------|---------------|
| `connections_accepted` | 1 |
| `connections_rejected` | 0 |
| `frames_received` | Number of frames sent |
| `frames_rejected` | 0 |
| `frames_dispatched` | Number of frames successfully routed |
| `frames_dropped` | 0 |
| `frames_dispatch_failed` | 0 |

## 9. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Waydroid container | Phase 5 blocked | Cannot test cross-container transfer |
| No socket sharing | No container filesystem to mount | Cannot configure socket path |
| Unknown UID mapping | No container to inspect | Cannot configure `expected_uid` |
| No real DMA-BUF fd | No Android buffer source | Cannot test FD identity |

## 10. Files Created

- `android/MAI_M3_10_PHASE_7_FD_TRANSFER.md` — this document

No source code changes in this phase.

## 11. Next Steps

When Waydroid and Hyprland are available:

1. Configure socket path visible to both container and host
2. Determine host-mapped UID of agent process
3. Configure listener with `expected_uid`
4. Deploy agent, connect, send frames
5. Verify FD identity via `fstat()` comparison
6. Test reconnection, timeouts, shutdown
