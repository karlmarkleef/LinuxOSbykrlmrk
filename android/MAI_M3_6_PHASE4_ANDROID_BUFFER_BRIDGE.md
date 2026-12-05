# MAI M3.6 — Phase 4: Android Buffer Bridge

**Date:** 2026-11-20  
**Component:** `mai-graphics-bridge/src/android_dmabuf.rs`, `service.rs`; `mai-android-runtime/src/lib.rs`  
**Environment:** WSL2 Arch Linux; no Waydroid, no LXC, no container agent

---

## 1. Status

| Capability | Status | Evidence |
|------------|--------|----------|
| Versioned wire format (header + one fd) | **IMPLEMENTED / UNIT TESTED** | 48-byte LE header, magic `0x4D414942`, version 1 |
| `SCM_RIGHTS` receive with `MSG_CMSG_CLOEXEC` | **IMPLEMENTED / UNIT TESTED** | `receives_single_fd_and_metadata` |
| Exactly one fd enforced | **IMPLEMENTED / UNIT TESTED** | extra fds closed, then error |
| Sender verification (`SO_PEERCRED`) | **IMPLEMENTED / UNIT TESTED** | UID mismatch rejected before receive |
| Descriptor validation | **IMPLEMENTED / UNIT TESTED** | magic/version/length/fourcc/geometry/stride |
| Runtime → service → bridge integration | **IMPLEMENTED / UNIT TESTED** | `AndroidRuntime::present_android_buffer` |
| Socket listener / accept loop | **NOT IMPLEMENTED** | receiver is a library function; no bind/listen/accept |
| In-container Android agent | **NOT IMPLEMENTED** | not part of this repository |
| Live Waydroid acquisition | **BLOCKED** | no Waydroid/container and no host-visible AHardwareBuffer fd |
| End-to-end Android frame display | **BLOCKED** | requires both of the above plus Phase 3 compositor support |

---

## 2. Why an Agent Boundary Exists

Upstream Waydroid renders Android applications inside its own container
compositor and composites them to the host; it does not expose an
`AHardwareBuffer` DMA-BUF file descriptor to the host through a documented
interface. MAI therefore cannot open a Waydroid path and read an Android buffer.

The only sound boundary is a cooperating in-container agent that:

1. owns or receives the Android `AHardwareBuffer` / render-node allocation;
2. obtains its DMA-BUF fd (e.g. via `AHardwareBuffer_getNativeHandle`-style
   access inside the container);
3. `dup()`s the fd for the host;
4. sends exactly one fd plus a validated header over a Unix datagram socket.

**This repository implements only the host side of that contract.** No agent,
no socket listener, and no Waydroid hook are included. Live acquisition is
therefore not claimed.

## 3. Wire Format

One Unix datagram per frame. Header is exactly 48 bytes, little-endian. Parsing
accepts datagrams ≥ 48 bytes and ignores trailing bytes; the control message
must carry exactly one fd.

| Offset | Size | Field |
|--------|------|-------|
| 0  | 4 | magic `0x4D414942` (`"MAIB"`) |
| 4  | 2 | protocol version (`1`) |
| 6  | 2 | header length (`48`) |
| 8  | 4 | DRM fourcc |
| 12 | 4 | width (pixels) |
| 16 | 4 | height (pixels) |
| 20 | 4 | stride (bytes) |
| 24 | 8 | DRM modifier |
| 32 | 8 | producer timestamp (ns) |
| 40 | 8 | Android surface ID |

Validation rejects:

- bad magic, unsupported version, wrong header length;
- unknown fourcc (`FormatNotSupported`);
- zero width/height;
- zero stride or stride < width;
- datagrams shorter than 48 bytes;
- `MSG_CTRUNC` / `MSG_TRUNC`;
- zero fds or more than one fd in `SCM_RIGHTS`.

Extra fds are closed before the datagram is rejected, so malformed input cannot
leak descriptors.

## 4. fd Reception and Trust

`recv_android_dmabuf`:

- uses `recvmsg(..., MSG_CMSG_CLOEXEC)` so the received fd is not inherited
  across `exec`;
- wraps the first fd in `OwnedFd` immediately;
- returns `Ok(None)` for `EAGAIN`/`EWOULDBLOCK` (non-blocking, no frame pending)
  and `ECONNRESET` (peer closed);
- returns an error for any other `recvmsg` failure.

`recv_android_dmabuf_from_peer(socket_fd, expected_uid)` additionally queries
`SO_PEERCRED` **before** receiving and rejects a sender whose effective UID does
not match `expected_uid`. The kernel-provided credentials cannot be forged by
the peer. On mismatch the datagram remains queued, so a trusted caller can still
receive it.

Recommended production policy (not yet wired):

- create the socket with restrictive permissions (`0700` directory, `0600`
  socket) so only the container UID can connect;
- verify `expected_uid` (and optionally GID/PID ancestry) on every accepted
  connection;
- accept one connected socket per agent, not a shared datagram fan-in.

## 5. Service and Runtime Integration

```text
AndroidRuntime::present_android_buffer(app_id, descriptor, OwnedFd)
        │  resolves app → reserved graphics surface ID
        │  rejects descriptor.surface_id mismatch
        ▼
GraphicsServiceHandle::present_dmabuf(surface_id, package, activity, descriptor, fd)
        │  mpsc command to the dedicated graphics thread
        ▼
GraphicsBridge::present_android_buffer(surface_id, &AndroidSurface)
        │
        ▼
WaylandSurface (Phase 2/3)
```

Design points:

- The `GraphicsBridge` is constructed **inside** the service thread because the
  DRM/GBM backend is `!Send`; the runtime holds only a `GraphicsServiceHandle`.
  This replaces an unsound `unsafe impl Send/Sync` approach.
- The runtime takes `OwnedFd` by value, so ownership is unambiguous: on success
  the service wraps and closes it; on error it is closed by the service side.
- `descriptor.surface_id` must equal the app's reserved surface ID; both the
  service and the runtime enforce this independently.
- App stop destroys the app's Wayland surface via the service
  (`has_surface` → `destroy_surface`).
- No mock fallback: without a graphics service, presentation returns
  `ResourceUnavailable`; without a compositor, the service returns an explicit
  protocol/configuration error.

## 6. Tests

| Test | Proves |
|------|--------|
| `descriptor_roundtrip_is_lossless` | encode/parse fidelity |
| `parser_rejects_wrong_magic_and_version` | versioned protocol |
| `parser_rejects_bad_geometry_and_format` | geometry/fourcc rejection |
| `receives_single_fd_and_metadata` | fd + metadata delivery |
| `datagram_without_fd_is_rejected` | no synthetic fd |
| `empty_nonblocking_socket_returns_none` | idle ≠ error |
| `peer_credentials_report_the_expected_uid` | real `SO_PEERCRED` UID/GID |
| `peer_uid_mismatch_is_rejected_before_receiving` | trust boundary |
| `service_rejects_presentation_without_wayland` | explicit failure, metrics counted |
| `shutdown_stops_accepting_work` | lifecycle |
| `present_buffer_without_graphics_service_is_resource_unavailable` | runtime boundary |
| `present_buffer_rejects_mismatched_surface_id` | ID binding |
| `attaching_graphics_service_enables_graphics` | service attach |

## 7. Blocked Items and Exact Prerequisites

| Blocked item | Exact prerequisite |
|--------------|--------------------|
| Live Waydroid buffer | Waydroid (or an equivalent Android container) running on a host with a real DRM render node |
| Host fd delivery | An in-container agent implementing the Phase 4 wire format, plus the host listener/accept loop |
| UID policy validation in production | Known container UID/GID and socket permissions |
| End-to-end frame | All of the above + Phase 3 `zwp_linux_dmabuf_v1` compositor |
| Multi-buffer / fence synchronization | Explicit sync protocol or Android fence fd in the wire format (not implemented) |

---

*Phase 4 result: the host-side acquisition contract and its trust checks are
implemented and unit tested. The Android agent, host listener, live Waydroid
acquisition and end-to-end presentation are not implemented/validated.*
