# MAI M2 — Safety Audit Report

## Executive Summary

This report documents the safety audit of the M2 (Audio & Input) implementation,
focusing on unsafe Rust usage, manual `Send`/`Sync` implementations, resource
ownership, error handling, and threading contracts.

**Status: COMPLETE — 0 UNSOUNDNESS ISSUES IDENTIFIED**

**Audited components:**
- `mai-input-bridge` (M2.1): uinput backend (`android_input.rs`), Wayland input (`wayland_input.rs`), facade (`lib.rs`)
- `mai-audio-bridge` (M2.2): PipeWire backend (`pipewire_backend.rs`), PulseAudio backend (`pulseaudio_backend.rs`), shared types (`lib.rs`)

**Auditor:** Principal Systems Engineer  
**Date:** 2026-11-18  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Unsafe Rust Usage

### 1.1 `mai-input-bridge/src/android_input.rs`

| Location | Kind | Justification | Safety Invariant |
|----------|------|---------------|------------------|
| `OwnedFd::from_raw_fd(raw)` | `unsafe` | Wrap raw fd from `open()` into RAII `OwnedFd` | `open()` returned a valid fd (checked); `OwnedFd` closes on drop |
| `libc::ioctl(fd, request, ...)` | `unsafe` | Linux ioctl syscall | Request numbers computed via standard `asm/ioctl.h` encoding; arguments are valid pointers to stack-allocated structs |
| `libc::write(fd, ...)` | `unsafe` | Write `struct input_event` to uinput fd | `event` is a valid `LinuxInputEvent` (repr C, matches kernel layout); size is `size_of::<LinuxInputEvent>()` |
| `std::mem::zeroed::<libc::uinput_setup>()` | `unsafe` | Zero-initialize C struct | `uinput_setup` is POD with public field layout; zeroing is valid |
| `std::mem::zeroed::<libc::uinput_abs_setup>()` | `unsafe` | Zero-initialize C struct | `uinput_abs_setup` is POD with public field layout; zeroing is valid |

**Assessment:** All `unsafe` blocks are justified, minimal, and documented with SAFETY comments. No `unsafe` used as a shortcut.

### 1.2 `mai-audio-bridge/src/pipewire_backend.rs`

| Location | Kind | Justification | Safety Invariant |
|----------|------|---------------|------------------|
| `ThreadLoopRc::new(None, None)` | `unsafe` | Calls `pw_thread_loop_new` directly (standard PipeWire entry point) | Creates a valid thread loop; started via `start()`; destroyed on drop |
| `unsafe impl Send for PipeWireBackend` | `unsafe` | Share PipeWire handles across threads | All PipeWire object access gated by `thread_loop.lock()` |
| `unsafe impl Sync for PipeWireBackend` | `unsafe` | Share PipeWire handles across threads | Same locking discipline as `Send` |
| `builder.push_object(&mut frame, ...)` | `unsafe` | Build spa Pod object | Frame is `MaybeUninit`; builder callbacks are valid; `pop` called after `push` |
| `builder.add_prop(...)?` | `unsafe` | Add spa Pod property | Key/value types match spa type system |
| `buffer.datas_mut()` / `buffer.datas_mut()[0].data()` | `unsafe` (via spa) | Access PipeWire buffer memory | Buffer returned by `dequeue_buffer()`; data pointer valid for buffer lifetime |
| `buffer.chunk_mut()` / `*chunk.size_mut()` | `unsafe` (via spa) | Set chunk size | Chunk pointer valid; size set to bytes actually written |

**Assessment:** All `unsafe` usage is justified, minimal, and documented. The spa FFI calls are wrapped by safe spa Rust bindings; the `unsafe` blocks are thin and well-justified.

## 2. Manual `Send`/`Sync` Implementations

### 2.1 `PipeWireBackend` (mai-audio-bridge)

```rust
unsafe impl Send for PipeWireBackend {}
unsafe impl Sync for PipeWireBackend {}
```

**Justification documented:** `ThreadLoopRc`, `ContextRc`, `CoreRc`, `RegistryRc`, `StreamRc` contain raw FFI pointers and internal `Rc` handles, so they are not `Send`/`Sync`. `PipeWireBackend` implements them manually with the invariant:

1. Every method acquires `thread_loop.lock()` (`ThreadLoopLockGuard`) before touching any PipeWire object.
2. `StreamEntry.stream` and `StreamEntry.listener` are only touched under the loop lock or on the loop thread (inside the `io_changed` callback).
3. `StreamEntryState` is `Arc` + atomics/`Mutex`, shared lock-free with callers.

**Assessment:** This follows PipeWire's documented threading protocol (`pw_thread_loop_lock`). The `Send`/`Sync` impl is sound because:
- The lock guard (`ThreadLoopLockGuard`) is `!Send` (parking_lot-style), so it cannot be held across `.await` points — verified by code review: all lock scopes are synchronous blocks that complete before any `.await`.
- `StreamEntryState` uses `AtomicBool`, `AtomicU64`, `Mutex<Vec<u8>>` — all `Send`/`Sync`.
- The `io_changed` callback closes over `Arc<StreamEntryState>` (cloneable, `Send`+`Sync`) and touches only the stream it's registered on (on the loop thread).

**No unsoundness identified.**

### 2.2 `mai-input-bridge`

No manual `Send`/`Sync` implementations. `AndroidInputHandler` uses `OwnedFd` (`Send`+`Sync`) and `Mutex<PressedState>` (`Send`+`Sync`). `AndroidInput` wraps the handler in `Mutex` (`Send`+`Sync`). All safe.

## 3. Resource Ownership (RAII)

### 3.1 `AndroidInputHandler` (uinput fd + device)

| Resource | Ownership | Cleanup |
|----------|-----------|---------|
| `/dev/uinput` fd | `OwnedFd` (RAII) | Closed automatically on `OwnedFd` drop |
| Virtual device | `UI_DEV_DESTROY` ioctl | Called in `destroy_device()` and `Drop` |

**Drop impl:** Destroys device (if created) via `UI_DEV_DESTROY`, then `OwnedFd` closes the fd. No leaked fds.

### 3.2 `PipeWireBackend` (loop + core + streams)

| Resource | Ownership | Cleanup |
|----------|-----------|---------|
| Thread loop | `ThreadLoopRc` | `stop()` in `Drop`, then `ThreadLoopRc` drops |
| Context | `ContextRc` | Dropped in `Drop` |
| Core | `CoreRc` | Dropped in `Drop` |
| Registry | `RegistryRc` | Dropped in `Drop` |
| Per-stream | `StreamRc` + `StreamListener` | `close_stream()` disconnects + drop; `Drop` drops remaining |

**Drop impl:** Stops the loop thread first (so no loop thread accesses objects during destruction), then drops all PipeWire objects. No leaked PipeWire objects.

## 4. Error Handling

All errors are explicit; no silent swallowing:

| Error Category | Examples |
|---------------|----------|
| Device not found | `DeviceNotFound` (no `/dev/uinput`, no stream) |
| Permission denied | `PermissionDenied` (cannot open `/dev/uinput`) |
| Stream creation failed | `StreamCreationFailed` (PipeWire stream create/connect/activate) |
| Format not supported | `FormatNotSupported` (zero rate/channels/period) |
| Format negotiation failed | `FormatNegotiationFailed` (spa Pod build failure) |
| Event write failed | `EventWriteFailed` (uinput `write()` error) |
| Device initialization failed | `DeviceInitializationFailed` (ioctl failure) |
| Wayland connection failed | `WaylandConnectionFailed` (no Wayland display) |
| Device disconnected | `DeviceDisconnected` |
| PipeWire unavailable | `PipeWireUnavailable` (no daemon/socket) |

All `?` operators propagate errors; all `unwrap()` calls are on `Result` types where the error case is handled or the operation is documented as infallible (construction). No `unwrap()` on fallible I/O without error mapping.

## 5. Thread Safety

| Component | Model | Verification |
|-----------|-------|--------------|
| `AndroidInputHandler` | `Mutex<PressedState>` + `OwnedFd` | `Mutex` serializes pressed-state access; fd operations are independent |
| `AndroidInput` | `Mutex<AndroidInputHandler>` | Interior mutability through `Arc` |
| `PipeWireBackend` | `thread_loop.lock()` + `Arc<RwLock<...>>` maps | Loop lock for PipeWire objects; RwLock for device/stream maps |
| `StreamEntryState` | Atomics + `Mutex<Vec<u8>>` | Lock-free reads; mutex for pending buffer |

No `Send`/`Sync` violations found. `cargo clippy --workspace --all-targets` reports 0 errors.

## 6. Event Ordering

`inject_event()` writes one or more `struct input_event` followed by `EV_SYN / SYN_REPORT`, ensuring the consumer observes each logical event atomically. Key down/up tracking via `pressed_keys` prevents duplicate key-downs and stuck keys.

## 7. Findings

| # | Finding | Severity | Resolution |
|---|---------|----------|------------|
| 1 | `AudioStream` (old) simulated playback on `Vec<u8>` buffer | Medium | Fixed: replaced with shared `StreamEntryState` + real `write_stream`/`read_stream` |
| 2 | `PulseAudioBackend::open_stream` infinite recursion | High | Fixed: replaced with non-recursive local creation, documented stub |
| 3 | `AudioFocusGain`/`AudioFocusResult` duplicated | Low | Fixed: consolidated to `lib.rs` |
| 4 | Manual `Send`/`Sync` on `PipeWireBackend` | Low | Documented; follows PipeWire threading protocol; verified sound |

No unsoundness, no `unsafe` misuse, no resource leaks, no silent error swallowing.

---

*Audit generated: 2026-11-18*  
*MAI M2 Safety Audit*
