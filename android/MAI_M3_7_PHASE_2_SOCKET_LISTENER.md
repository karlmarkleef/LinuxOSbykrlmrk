# MAI M3.7 Phase 2 — Real Socket Listener

**Status:** IMPLEMENTED — UNIT TESTED  
**Date:** 2026-11-20  
**Classification:** UNIT TESTED

## 1. Objective

Implement the host-side Android DMA-BUF acquisition listener:
- Real `SOCK_SEQPACKET` Unix-domain socket bind/listen/accept
- `SO_PEERCRED` UID (and optional GID) sender verification before accepting data
- Descriptor routing to `GraphicsService` via a dedicated dispatcher thread
- Bounded idle timeouts, reconnect support, graceful shutdown
- No rendering-thread blocking, no fd leaks, no deadlocks
- Acquisition success/failure metrics

## 2. Design

### 2.1 File

`android/mai-graphics-bridge/src/android_listener.rs` — new module.

### 2.2 Architecture

```
┌─────────────────┐     SCM_RIGHTS + 48-byte header     ┌──────────────────┐
│ Android Agent   │ ───────────────────────────────────►│ Unix socket      │
│ (container)     │                                     │ (SOCK_SEQPACKET) │
└─────────────────┘                                     └────────┬─────────┘
                                                                 │
                                                          ┌──────▼──────┐
                                                          │ listener    │
                                                          │ thread      │
                                                          │  - accept   │
                                                          │  - SO_PEERCRED│
                                                          │  - recvmsg  │
                                                          │  - fd validation│
                                                          └──────┬──────┘
                                                                 │ bounded channel
                                                          ┌──────▼──────┐
                                                          │ dispatcher  │
                                                          │ thread      │
                                                          │  - consumer │
                                                          │  - timeout  │
                                                          └──────┬──────┘
                                                                 │
                                                          ┌──────▼──────┐
                                                          │ GraphicsService│
                                                          │ (bridge thread)│
                                                          └─────────────┘
```

### 2.3 Threads

1. **Listener thread** (`mai-android-dmabuf-listener`):
   - `poll()` on the bound socket, a wake pipe, and any active agent connection
   - `accept4()` new connections with `SOCK_CLOEXEC | SOCK_NONBLOCK`
   - `SO_PEERCRED` UID/GID verification on every connection
   - `recv_android_dmabuf_from_peer_checked()` per datagram
   - Distinguishes `Idle`, `PeerClosed`, and `Frame` outcomes
   - Enqueues validated frames into a bounded `sync_channel`
   - Closes idle connections after `idle_timeout`

2. **Dispatcher thread** (`mai-android-dmabuf-dispatcher`):
   - `recv_timeout()` from the bounded channel
   - Calls `AndroidFrameConsumer::consume()` (default: `GraphicsServiceConsumer`)
   - `GraphicsServiceConsumer` calls `GraphicsService::present_dmabuf()` with `dispatch_timeout`
   - On shutdown, drains remaining queue entries (closing their fds) then calls `consumer.shutdown()`

### 2.4 Security

- Socket file mode `0600` by default
- `SO_PEERCRED` UID check at accept time (kernel-provided, unforgeable)
- Optional GID check
- Only one agent connection at a time; additional connections rejected
- Malformed datagrams, missing fds, extra fds, truncated control data all rejected
- Every `SCM_RIGHTS` fd is wrapped in `OwnedFd` immediately; all error paths close fds
- Socket path validated for length (fits `sockaddr_un.sun_path`) and interior NULs

### 2.5 Graceful Shutdown

- `shutdown()` signals both threads (non-blocking)
- `wait()` joins both threads and removes the socket file (only if the inode matches the bound one)
- `Drop` calls `wait()` as a last resort
- Idempotent: safe to call `shutdown()`/`wait()` multiple times

### 2.6 Metrics

`AndroidListenerMetrics` tracks:
- `connections_accepted`, `connections_rejected`, `connections_closed`
- `frames_received`, `frames_rejected`, `frames_dropped`
- `frames_dispatched`, `frames_dispatch_failed`
- `frame_timestamp_anomalies`
- `total_acquisition_ns`, `max_acquisition_ns`, `last_acquisition_ns`
- `total_dispatch_ns`, `max_dispatch_ns`, `last_dispatch_ns`
- `uptime_ns`

Acquisition latency is `CLOCK_MONOTONIC - producer timestamp`, only recorded when the timestamp is plausible (non-zero, not future, within 60s).

## 3. Integration

The `GraphicsServiceConsumer` routes frames to the existing `GraphicsServiceHandle::present_dmabuf()`, which sends a `GraphicsCommand::Present` to the graphics service thread. The listener never touches the rendering/Wayland thread directly.

`AndroidRuntime` can construct an `AndroidDmabufListener` and attach it; `present_android_buffer` already routes through `GraphicsServiceHandle`.

## 4. Files Changed / Created

- `android/mai-graphics-bridge/src/android_listener.rs` — **NEW**: listener, dispatcher, consumer, metrics, tests
- `android/mai-graphics-bridge/src/lib.rs` — added `pub mod android_listener`
- `android/mai-graphics-bridge/src/android_dmabuf.rs` — `AndroidDmabufReceive` enum, `_checked` recv variants (supports idle vs peer-closed distinction)
- `android/mai-graphics-bridge/src/service.rs` — added acquisition/dispatch metrics to `GraphicsServiceMetrics`

## 5. Tests Run (all passing)

| Test | Purpose |
|------|---------|
| `listener_accepts_and_dispatches_a_frame` | End-to-end frame flow through listener → dispatcher → consumer |
| `listener_rejects_a_peer_with_the_wrong_uid` | SO_PEERCRED UID rejection |
| `listener_survives_agent_reconnect` | Reconnect after peer close |
| `listener_rejects_a_datagram_without_an_fd` | Missing fd rejection |
| `listener_closes_idle_agent_and_allows_reconnect` | Idle timeout + reconnect |
| `shutdown_is_idempotent_and_removes_the_socket` | Graceful shutdown, socket file cleanup |
| `config_rejects_insecure_and_invalid_values` | Config validation |
| `frame_age_rejects_anomalous_clock_domains` | Timestamp sanity checks |

Plus `android_dmabuf` recv tests:
- `exact_header_length_is_required`
- `zero_length_datagram_with_fd_is_rejected`
- `multiple_fds_are_rejected`
- `peer_close_is_reported_separately_from_idle`

## 6. Blockers

None for the listener itself. Hardware validation (real Android agent sending real DMA-BUF fds) requires an Android container — see Phase 1 blockers.

## 7. Classification

**UNIT TESTED** — all listener behavior verified with synthetic fds in unit tests only. No production Android container or real DMA-BUF fd has been used.
