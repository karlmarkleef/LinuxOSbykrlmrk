# MAI M3.8 Phase 4 — Container Communication

**Status:** DESIGNED — HOST LISTENER IMPLEMENTED (M3.7)  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** No Android container available (see Phase 0 audit). Cross-container communication cannot be live-tested.

## 1. Scope

Connect the Android agent to the existing Rust `AndroidListener` (implemented in M3.7 as `android_listener.rs`). Verify:

- Socket path visibility across container/host boundary
- Filesystem permissions
- UID/GID mapping across user namespaces
- `SO_PEERCRED` behavior
- SELinux permissions
- `SCM_RIGHTS` transfer
- FD ownership
- Reconnection
- Shutdown
- Multiple buffer transfers

## 2. Existing Host Listener (M3.7)

The `AndroidDmabufListener` in `android/mai-graphics-bridge/src/android_listener.rs` provides:

- `SOCK_SEQPACKET` Unix-domain socket bind/listen/accept
- `SO_PEERCRED` UID (+ optional GID) verification at accept time
- Bounded channel between listener thread and dispatcher thread
- `GraphicsServiceConsumer` routes frames to `GraphicsService::present_dmabuf()`
- Idle timeouts and reconnect support
- Graceful shutdown (socket file removed on `Drop`)
- `AndroidListenerMetrics` with acquisition/dispatch counters

Configuration via `AndroidDmabufListenerConfig`:
- `socket_path` — Unix socket path (default: `$MAI_ANDROID_DMABUF_SOCKET`, `$XDG_RUNTIME_DIR/mai-android-dmabuf.sock`, or `/tmp/mai-android-dmabuf.sock`)
- `expected_uid` — host-mapped UID the agent must run as
- `expected_gid` — optional GID check
- `socket_mode` — default `0600`
- `idle_timeout` — default 10s
- `dispatch_timeout` — default 5s
- `queue_capacity` — default 4

## 3. Socket Path Visibility

The socket file must be on a filesystem visible to both the Android container and the Linux host. Options:

| Option | Mechanism | Feasibility |
|--------|-----------|-------------|
| Bind mount | Host path bind-mounted into container | Requires container config |
| 9p/virtiofs | Shared filesystem | Requires container support |
| `/tmp` on shared rootfs | Same filesystem | Only if container shares host rootfs |

With no container available, this cannot be configured or tested.

## 4. UID/GID Mapping Across Container Boundary

**Critical security requirement:** Do not assume Android container UID equals Linux host UID.

Android runs apps under `u0_a*` UIDs (typically `10000+`) inside the container's user namespace. Across a user namespace boundary, the host sees a **mapped** UID that may differ from the container-internal UID.

### 4.1 Determining the host-mapped UID

When a user namespace maps container UID 10000 to host UID 1000, `SO_PEERCRED` on the host side of the socket reports host UID 1000. The host listener must be configured with the **host-mapped** UID, not the container-internal UID.

To determine the mapping:
1. Inspect `/proc/<pid>/uid_map` inside the container (shows container→host UID mapping)
2. Or inspect `/proc/<pid>/uid_map` on the host for the container init process

### 4.2 Listener configuration

```rust
let config = AndroidDmabufListenerConfig {
    socket_path: "/run/mai/android-dmabuf.sock".into(),
    expected_uid: <host-mapped UID of agent>,  // NOT container-internal UID
    expected_gid: None,
    socket_mode: 0o600,
    ...
};
```

The listener rejects connections from any UID that doesn't match `expected_uid`. This prevents unauthorized processes from sending DMA-BUF fds.

## 5. `SO_PEERCRED` Behavior

`SO_PEERCRED` is a kernel-provided, unforgeable credential. It returns:
- `pid` — process ID as seen by the host kernel
- `uid` — effective user ID
- `gid` — effective group ID

The listener calls `peer_credentials()` (already in `android_dmabuf.rs`) on each accepted connection and compares `uid` against `expected_uid`. Mismatched connections are rejected before any data is received.

**Never disable `SO_PEERCRED`** to work around permission issues. If the UID doesn't match, fix the container user namespace mapping or the listener configuration.

## 6. `SCM_RIGHTS` Transfer

The agent sends exactly one fd per datagram via `SCM_RIGHTS`. The host:

1. Receives the fd with `MSG_CMSG_CLOEXEC` (not inherited across `exec`)
2. Wraps it in `OwnedFd` immediately
3. Validates exactly one fd (rejects zero or multiple)
4. Transfers ownership into `AndroidSurface` (whose `Drop` closes the fd)

Every error path closes installed fds — no leaks.

## 7. FD Ownership

- **Agent:** `dup()`s the DMA-BUF fd from `native_handle->data[0]`, sends the duplicate, closes its local copy after send
- **Host:** `OwnedFd` wraps the received fd; `AndroidSurface::Drop` closes it
- **Compositor:** `zwp_linux_buffer_params_v1::add()` borrows the fd for import; the fd remains owned by `AndroidSurface` until compositor releases via `wl_buffer.release`

No double-close. No fd leaks.

## 8. Reconnection

The listener accepts one agent connection at a time. Additional connections are rejected. When the agent disconnects:

1. Host detects `ECONNRESET`/`POLLHUP`
2. Closes the connection, increments `connections_closed`
3. After `idle_timeout`, allows a new connection
4. Agent reconnects with backoff retry

## 9. Shutdown

- `AndroidDmabufListener::shutdown()` signals both threads (non-blocking)
- `wait()` joins both threads and removes the socket file
- `Drop` calls `wait()` as a last resort
- Idempotent: safe to call multiple times

## 10. Cross-Container Integration Test (Planned)

A dedicated integration test would:

1. Start the host listener with a known `expected_uid`
2. Start the Android agent inside the container connecting to the socket
3. Have the agent acquire a buffer and send it via `SCM_RIGHTS`
4. Verify the host receives the frame, validates the fd, and routes to `GraphicsService`
5. Verify metrics: `connections_accepted == 1`, `frames_received == 1`, `frames_dispatched == 1`
6. Test reconnect: disconnect agent, reconnect, send another frame
7. Test shutdown: stop agent, verify host cleans up socket file

**Blocked:** Cannot execute without an Android container.

## 11. Files Changed / Created

- `android/MAI_M3_8_PHASE_4_CONTAINER_COMMUNICATION.md` — this document

No source code changes in this phase (host listener already implemented in M3.7).

## 12. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | No waydroid, lxc, adb | Cannot test cross-container FD transfer |
| Missing binder/ashmem kernel modules | `modprobe` fails | Waydroid cannot run |
| Unknown UID mapping | No container to inspect | Cannot configure `expected_uid` correctly |
| No socket sharing mechanism | No container filesystem to mount | Cannot configure socket path visibility |

## 13. Next Steps

1. Write Phase 5 buffer import integration documentation.
2. When a container is available: configure socket path, determine host-mapped UID, run the integration test.
3. Verify `SO_PEERCRED` rejects wrong-UID connections.
4. Verify `SCM_RIGHTS` fd transfer works across the container boundary.
