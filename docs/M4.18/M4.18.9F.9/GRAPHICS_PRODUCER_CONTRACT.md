# Graphics Producer ↔ Host Presentation Contract

Milestone: M4.18.9F.9
Date: 2026-12-09
Scope: contract and gap analysis only. **No graphics source was modified in
F.9.** Graphics source is owned by Antigravity; changes require coordination.
Status: BLOCKED — no app-connected producer, no multi-plane/fence path, no
`xdg_toplevel` lifecycle, and no runtime frame/window verification.

## 1. Evidence of the current implementation

All paths are relative to `H:\LinuxOSbykrlmrk\android`.

### 1.1 Host receive boundary

- `mai-graphics-bridge/src/android_dmabuf.rs:18-35` documents the wire format:
  a 48-byte little-endian header (`MAIB`, version 1) plus **exactly one**
  `SCM_RIGHTS` fd per datagram.
- Header fields are: magic, version, header length, DRM fourcc, width, height,
  stride, modifier, timestamp, surface ID. There is no plane count, no
  per-plane offset, no damage rectangle, and no fence fd.
- `android_dmabuf.rs:100-116` validates a single stride against plane 0.
  `DrmFormat::bytes_per_pixel` comments that MAI currently transfers the first
  (luma) plane only (`mai-graphics-bridge/src/lib.rs:797-803`).
- `mai-graphics-bridge/src/android_listener.rs:1-25` implements a
  `SOCK_SEQPACKET` listener with `SO_PEERCRED` checks, a mode-0600 socket,
  bounded queueing, and a dispatcher thread handling one fd per frame.

### 1.2 Host presentation boundary

- `mai-graphics-bridge/src/wayland_surface.rs:232-303` (`new_dmabuf`) creates a
  `zwp_linux_buffer_params_v1`, calls `add` once with `plane_idx = 0`, then
  `create_immed`.
- `wayland_surface.rs:313-373` (`submit_dmabuf`) repeats the single-plane
  import, applies full-surface damage, attaches, commits, flushes, and retires
  the previous `wl_buffer` until the compositor releases it.
- Buffer reuse timing is explicitly left to "the Android producer's fences"
  (`wayland_surface.rs:308-312`). No fence is sent or waited on.
- `mai-graphics-bridge/src/android_surface.rs:128-143` builds a `BufferHandle`
  with exactly one `PlaneInfo`.
- `mai-graphics-bridge/src/lib.rs:591-637` (`submit_frame`) sets damage, then
  attaches the surface's existing buffer. The doc comment mentions a fence fd,
  but the code path does not consume one.
- A repository-wide search for `xdg_toplevel`, `XdgToplevel`, `xdg_surface`,
  and `create_xdg` under `android/` returns **no matches**. Wayland surfaces
  are bare `wl_surface` objects with no role.

### 1.3 In-container agent

`mai-android-agent` (C++17, NDK) is the only producer-side code found.

- `mai-android-agent/src/agent_main.cpp:63-68` selects one of two sources:
  `AgentOwnedBufferSource` or `ImageReaderBufferSource`.
- `agent_owned_buffer_source.cpp:1-4` states its own allocation "does NOT prove
  arbitrary application frame acquisition". It allocates one
  `AHardwareBuffer` (`R8G8B8A8_UNORM`, GPU color output + CPU read/write) and
  sends the same buffer repeatedly; it is a loopback/development source.
- `image_reader_buffer_source.cpp:2-3` requires "a cooperating producer (e.g.,
  an Android app rendering into a SurfaceView)". It exposes
  `producer_window()` at line 48 but no cooperating app that renders into that
  window exists in this repository.
- `fd_extractor.cpp:50-55` warns when `native_handle->numFds > 1` and sends
  the primary-plane fd only. `mai_protocol.h:1-3` confirms one fd per frame.
- Neither source exports an acquire fence, a release fence, per-plane
  metadata, or a damage rectangle. Both force `modifier = 0` and map the format
  to ARGB8888 (`image_reader_buffer_source.cpp:112-118`).

## 2. Contract, part A — protocol v1 (implemented, frozen)

The existing v1 boundary remains valid only for a single-plane, linear
ARGB8888/XRGB-family buffer with no explicit fence:

1. Unix `SOCK_SEQPACKET`, one datagram = one 48-byte header + exactly one fd.
2. Little-endian header; magic `0x4D414942`, version `1`, header length `48`.
3. One fd, `SCM_RIGHTS`, `MSG_CMSG_CLOEXEC`; zero or extra fds are rejected.
4. Peer UID (and optional GID) verified before and during receive.
5. Frame validation before import: non-zero surface ID, non-zero dimensions,
   positive stride, format supported, modifier-aware minimum row size.
6. The fd is owned by the host surface object and closed exactly once.

v1 is **not sufficient** for the product path because it cannot express
multi-plane YUV, explicit synchronization, partial damage, or app attachment.

## 3. Contract, part B — producer requirements

A producer is "app-connected" only if the frames originate from the Android
application's own rendering path (SurfaceFlinger/SurfaceView/ImageReader fed by
that app), not from a buffer the agent allocated for itself.

Required producer behavior:

1. **App attachment**
   - The agent must obtain the target app's `Surface`/`ANativeWindow` (or its
     `ImageReader` window must be handed to that app).
   - Agent-owned buffers may be used only as an explicit loopback test and must
     be labeled as such in metrics and logs. They must never satisfy a runtime
     verification claim.
2. **Buffer description**
   - Export width, height, DRM fourcc, DRM modifier, and **all planes**.
   - For each plane: fd (or a defined single-fd layout), offset, and stride.
   - Keep the `AHardwareBuffer`/`AImage` alive until the host confirms release.
3. **Synchronization**
   - Export an acquire fence (`sync_file` fd) per frame, or use a documented
     syncobj equivalent. The host must wait for it before sampling.
   - Define a release path so the producer can recycle the buffer only after
     the compositor has released the `wl_buffer`; the host must not rely on
     timing guesses.
4. **Damage and timing**
   - Send either an explicit damage rectangle (or region) or a flag meaning
     "full surface". The host may conservatively use full damage, but it must
     not invent a partial region.
   - Timestamps must be `CLOCK_MONOTONIC` nanoseconds. A timestamp from another
     clock domain must be marked invalid rather than compared.
5. **Identity and security**
   - `surface_id` must be non-zero, stable for the surface lifetime, and unique
     per app surface. Package/activity names are diagnostic only.
   - The agent must run as the UID/GID the listener expects; no world-writable
     socket or unverified peer.
6. **Lifecycle**
   - Define connect, first-frame, resize, format change, pause/resume,
     disconnect, and app-crash behavior.
   - On disconnect, the host must destroy the corresponding surface and buffers
     without leaving the compositor with a dangling buffer.

## 4. Contract, part C — host presentation requirements

The host currently cannot present a visible application window. A valid
presentation path requires:

1. **`xdg_toplevel` lifecycle**
   - Create `xdg_surface` + `xdg_toplevel` for each app surface.
   - Set title and `app_id`; handle `configure` (width, height, states),
     acknowledge it, and commit only after a valid configure.
   - Handle `close`, maximize/fullscreen state changes, and scale/transform.
2. **Buffer import**
   - Add every plane to `zwp_linux_buffer_params_v1`; honor the modifier
     exactly.
   - Reject unsupported format/modifier combinations instead of guessing.
3. **Synchronization**
   - Wait on the acquire fence (with a bounded timeout) before attaching.
   - Retire buffers until `wl_buffer.release`; never destroy a buffer the
     compositor may still sample.
4. **Damage**
   - Apply producer damage when valid; fall back to full-surface damage.
5. **Frame pacing**
   - Use `wl_surface.frame` callbacks or an equivalent policy; do not spin or
     present faster than the compositor consumes.
6. **Multi-plane formats**
   - Support at least NV12/NV21 and P010 per-plane fd/offset/stride; validate
     plane count against the format.
7. **Teardown**
   - Destroy `wl_buffer`, `xdg_toplevel`, `xdg_surface`, and `wl_surface` in
     protocol order; flush; close fds exactly once.

## 5. Contract, part D — required protocol v2 semantics

The exact byte layout is to be defined by the graphics owner. The following
semantics are required; F.9 does not implement them.

- A versioned header that rejects mismatched versions rather than parsing
  optimistically.
- `plane_count`, per-plane `offset`/`stride`, and a defined fd ordering.
- `fd_count` and strict validation: `fd_count` must equal
  `plane_count + fence_count` for the chosen encoding.
- At least one acquire-fence fd (or a documented alternative).
- A damage rectangle or an explicit full-damage flag.
- Flags for format/modifier validity and timestamp validity.
- Maximum dimensions, plane count, and fd count fixed and enforced before
  allocation.
- Backward compatibility rule: v1 datagrams remain accepted for the
  single-plane linear case, or are rejected explicitly; they must not be
  silently interpreted as v2.

## 6. Contract, part E — acceptance criteria

### Source-level (can be reviewed without runtime authorization)

- Producer can only claim "app-connected" when a real app path exists.
- Host has `xdg_toplevel` lifecycle code with configure handling.
- Host consumes and waits on an explicit fence; no comment-only claim.
- Multi-plane import is implemented and unit-tested with synthetic metadata.
- Header parse/serialize round-trip tests include malformed and truncation
  cases.
- No synthetic frame source is reachable from a production entry point.

### Runtime (requires explicit authorization; A1.0 NOT APPROVED)

1. A real Android app in the Waydroid/LXC container renders frames into the
   producer path.
2. Host listener metrics increase from that app's frames (not the agent-owned
   source).
3. Hyprland displays an `xdg_toplevel` window with the expected size and
   content.
4. Resize/configure, damage, buffer release, and app crash/restart behave
   without leaks or protocol errors.
5. A multi-plane format (NV12/NV21 or P010) is imported with correct planes and
   fence handling.
6. Evidence includes logs, frame counts, and a screenshot/recording; a mocked
   backend cannot satisfy this.

## 7. Status matrix

| Item | Status |
|---|---|
| v1 header + one-fd receive | Implemented (source), tested only by unit tests in prior milestones |
| Peer credential and socket hardening | Implemented (source) |
| Agent-owned loopback source | Implemented (source), not app-connected |
| ImageReader source | Implemented (source), no cooperating app found |
| App-connected producer | **Missing** |
| Multi-plane export/import | **Missing** (primary plane only) |
| Acquire/release fence path | **Missing** (primitives exist in `buffer_sync.rs`, not wired) |
| `xdg_toplevel`/configure lifecycle | **Missing** (no matches in `android/`) |
| Real frame rendered to Hyprland | **NOT RUN** |

## 8. Ownership and change control

- Graphics source is owned by Antigravity. This document is a contract and gap
  record; it does not authorize or perform source changes.
- Any implementation must be coordinated with the graphics owner and validated
  under a separately approved runtime operation.
- F.9 did not modify `android/mai-graphics-bridge/**` or
  `android/mai-android-agent/**`.
