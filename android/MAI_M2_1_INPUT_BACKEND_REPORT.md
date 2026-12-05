# MAI Milestone 2.1 — Real Linux Input Backend Implementation Report

## Executive Summary

This report documents the Milestone 2.1 implementation of the **mai-input-bridge** crate,
which transforms the input path from stub/placeholder implementations into a functional
real Linux input backend for the Mark Android Integration (MAI) stack.

**Status: IMPLEMENTATION COMPLETE — VALIDATION GREEN ON WSL2 ARCH LINUX (uinput hardware tests PENDING HARDWARE VALIDATION)**

The real input integration path `AndroidInput → Input Translation → Linux Input Backend`
has been implemented:

- A real **uinput backend** (`AndroidInputHandler`) backed by `/dev/uinput`, with full
  virtual device lifecycle (open, capability configuration, create, destroy) and RAII
  file-descriptor ownership.
- Real event injection via `write(struct input_event)` to the uinput device, covering
  keyboard, pointer motion, pointer buttons, scroll, touch and multi-touch.
- Real Android→Linux keycode translation with a complete evdev↔Android mapping table.
- Key down/up synchronization with duplicate key-down deduplication and pressed-key
  tracking to prevent stuck-key states.
- Release-on-shutdown / device-disconnection cleanup.
- Explicit error handling for all required failure modes; no silent error swallowing.
- A real Wayland connection attempt (`WaylandInputHandler`) that degrades gracefully
  when no compositor is available — **no fake global input polling API**.

No shell commands are used to simulate input, no fake device handles are created, and no
synthetic host input is injected during automated tests.

## 1. Implemented Modules

| Module | File | Role |
|--------|------|------|
| `android_input` | `android/mai-input-bridge/src/android_input.rs` | Real uinput backend (`AndroidInputHandler`, `LinuxInputEvent`) |
| `lib` (facade) | `android/mai-input-bridge/src/lib.rs` | `InputBridge`, `AndroidInput` (delegates to uinput handler), `WaylandInput`, `EventTranslator`, `InputBridgeError`, event types |
| `wayland_input` | `android/mai-input-bridge/src/wayland_input.rs` | `WaylandInputHandler`: real Wayland connection attempt |

The duplicate `event_translator.rs` module was removed (its functionality was superseded by
the canonical `EventTranslator` in `lib.rs`, which now holds the full mapping table plus
pressed-key state tracking).

### 1.1 Uinput backend (`AndroidInputHandler`)

- Owns `device_fd: Option<OwnedFd>` (RAII; `OwnedFd` closes the fd on drop).
- `open_device()` — opens `/dev/uinput` (`O_RDWR | O_CLOEXEC`), surfaces `DeviceNotFound`
  if the node is absent and `PermissionDenied` on open failure.
- `create_device()` — configures capabilities via the modern kernel uinput interface:
  `UI_SET_EVBIT`, `UI_SET_KEYBIT`, `UI_SET_RELBIT`, `UI_SET_ABSBIT`, `UI_ABS_SETUP`,
  `UI_DEV_SETUP` (`struct uinput_setup`), then `UI_DEV_CREATE`.
- `inject_event(&InputEvent)` — translates an `InputEvent` into one or more
  `struct input_event` writes ending with `EV_SYN / SYN_REPORT`, and tracks pressed
  keys/buttons internally.
- `release_pressed()` — emits release (value 0) for every tracked pressed key/button.
- `destroy_device()` — `UI_DEV_DESTROY`; best-effort release before destroy.
- `Drop` — destroys the device (if created) and closes the fd (RAII).
- No shell commands, no fake device handles.

### 1.2 Event translation (`EventTranslator`)

- Full Linux evdev → Android keycode mapping table (~100 entries) and the inverse
  Android → Linux table.
- `translate_android_to_linux()` — Android keycode → Linux keycode, key down/up state
  tracking (`pressed_keys`), duplicate key-down deduplication, release removes from the
  pressed set, `InvalidKeycode` for unknown/missing keycodes, `UnsupportedEvent` for
  pointer-button events without a button.
- Touch/multi-touch pointer identity and scroll/motion pass through to the backend.
- Gesture events are passed through (not fabricated into uinput events).

### 1.3 Facade wiring (`InputBridge` / `AndroidInput` / `WaylandInput`)

- `AndroidInput` holds a `Mutex<AndroidInputHandler>`; `inject()` lazily creates the
  uinput device on first use (so construction works without `/dev/uinput`, e.g. WSL2).
- `InputBridge::inject_event()` calls `translate_android_to_linux()` then delegates to
  the uinput backend.
- `InputBridge::stop()` releases all pressed keys/buttons and destroys the device
  (no stuck keys on shutdown).
- `WaylandInputHandler::new()` attempts a real `wayland_client::Connection::connect_to_env()`
  and returns `WaylandConnectionFailed` on failure. `WaylandInput` degrades to an
  unconnected state when no compositor is available — no fake connection, no fake polling.

## 2. Real Linux APIs Used

| API | Header | Use |
|-----|--------|-----|
| `open(/dev/uinput, O_RDWR\|O_CLOEXEC)` | `<fcntl.h>` | Open uinput device node |
| `ioctl` `UI_SET_EVBIT/KEYBIT/RELBIT/ABSBIT` | `<linux/uinput.h>` | Advertise event types/codes |
| `ioctl` `UI_ABS_SETUP` (`struct uinput_abs_setup`) | `<linux/uinput.h>` | Absolute axis ranges (touch) |
| `ioctl` `UI_DEV_SETUP` (`struct uinput_setup`) | `<linux/uinput.h>` | Device identity + name |
| `ioctl` `UI_DEV_CREATE` | `<linux/uinput.h>` | Create the virtual device |
| `write(fd, struct input_event)` | `<linux/input.h>` | Inject input events |
| `ioctl` `UI_DEV_DESTROY` | `<linux/uinput.h>` | Destroy the virtual device |
| `close` (via `OwnedFd` RAII) | `<unistd.h>` | Close the uinput fd |
| `Connection::connect_to_env()` | `wayland-client` | Real Wayland display connection |

`struct input_event` layout: `{ timeval time; u16 type; u16 code; s32 value; }`.

Ioctl request numbers are computed with the standard Linux `asm/ioctl.h` encoding
(nr bits [0:7], type [8:15], size [16:29], dir [30:31]) with `size = size_of::<T>()`.

## 3. Dependencies Introduced

No new crates were introduced. The implementation uses existing workspace dependencies:
`libc`, `nix` (`fs`, `process`), `tracing`, `wayland-client`. No Cargo.toml dependency
changes were required.

## 4. Android-to-Linux Event Mapping

| MAI/Android input | Linux (evdev/uinput) | Notes |
|-------------------|----------------------|-------|
| KeyPress/KeyRelease | `EV_KEY`, code, value 1/0 | Android keycode → evdev code via map; press=1, release=0 |
| PointerButtonPress/Release | `EV_KEY`, BTN_*, 1/0 | BTN_LEFT=0x110, BTN_RIGHT=0x111, BTN_MIDDLE=0x112, BTN_TOUCH=0x14a |
| PointerMotion | `EV_REL`, REL_X/REL_Y | Relative motion |
| PointerAxis (scroll) | `EV_REL`, REL_WHEEL | Vertical/horizontal scroll |
| TouchDown | `EV_ABS` ABS_MT_SLOT/TRACKING_ID/POSITION_X/Y + `EV_KEY` BTN_TOUCH=1 | Multi-touch slot |
| TouchUp | `EV_ABS` TRACKING_ID=-1 + `EV_KEY` BTN_TOUCH=0 | Lift finger |
| TouchMotion | `EV_ABS` POSITION_X/Y | Move tracked slot |
| TouchCancel | `EV_ABS` TRACKING_ID=-1 + `EV_KEY` BTN_TOUCH=0 | Cancel touch |
| Gestures | (pass through) | Not fabricatable as uinput events |

Key state: `pressed_keys: Mutex<HashSet<u32>>` prevents duplicate key-downs; release
removes; `release_pressed()` emits releases on shutdown/disconnection.

## 5. uinput Functionality

| Function | Status |
|----------|--------|
| Open `/dev/uinput` | ✅ Implemented (with permission/device-not-found errors) |
| Configure EV_BIT/KEY_BIT/REL_BIT/ABS_BIT | ✅ Implemented |
| Absolute axis setup (ABS_MT_*) | ✅ Implemented |
| Create virtual device (`UI_DEV_CREATE`) | ✅ Implemented |
| Destroy virtual device (`UI_DEV_DESTROY`) | ✅ Implemented |
| Write input events (`write(input_event)`) | ✅ Implemented (code path real; hardware-gated test opt-in) |
| Release pressed keys on shutdown | ✅ Implemented |
| RAII fd + device lifecycle (`Drop`) | ✅ Implemented |
| Physical uinput validation | ⬜ PENDING HARDWARE VALIDATION (no `/dev/uinput` in WSL2) |

## 6. Wayland Integration Status

- `WaylandInputHandler::new()` performs a **real** `wayland_client::Connection::connect_to_env()`
  attempt and returns `WaylandConnectionFailed` when no compositor/socket is available.
- Seat/keyboard/pointer/touch/gesture listeners are **not yet bound** — `poll_events()`
  returns no events rather than fabricating input. This is intentional: a normal Wayland
  client cannot observe global physical input, and no fake global input polling API exists.
- When Wayland is unavailable (WSL2), `WaylandInput` degrades to an unconnected state so
  `InputBridge` still constructs and the uinput injection path works independently.
- Hyprland-specific integration: not implemented; no compositor-bypass. Documented as
  future work.

## 7. Hyprland Compatibility Status

⬜ Not implemented. Hyprland-specific seat/input-capture integration is future work. The
current design (uinput injection + optional Wayland connection) is compatible with running
on a Hyprland Wayland session once seat listeners are bound; no Hyprland protocol
extensions are used and no compositor security is bypassed.

## 8. Permission Requirements

- `/dev/uinput` is a privileged interface. The backend opens it with `O_RDWR` and reports
  `PermissionDenied` if access is denied.
- MAI is **not** run as root merely to access uinput; access requires the user to be in a
  group with `/dev/uinput` permission (typically `input`) or appropriate udev rules.
- MAI does **not** modify host permissions, create udev rules, or change kernel settings
  automatically.
- Least-privilege model: open `/dev/uinput` only when needed, keep the fd for the device
  lifetime, close/destroy on drop.

## 9. Test Results

| Suite | Result |
|-------|--------|
| Unit tests (`cargo test -p mai-input-bridge --lib`) | 13 passed, 0 failed |
| Integration tests (`tests/uinput_integration.rs`) | 5 passed (3 skipped: no `/dev/uinput` / write opt-in) |
| `cargo check -p mai-input-bridge` | ✅ Green |
| `cargo fmt --all -- --check` | ✅ Clean |
| `cargo clippy -p mai-input-bridge --all-targets` | ✅ 0 errors |
| `cargo check --workspace` | ✅ Green |
| `cargo test --workspace` | ✅ 0 failures |

uinput-dependent integration tests skip explicitly when `/dev/uinput` is unavailable
(WSL2) — a skip is not counted as a pass. Event-write validation against the real device
is PENDING HARDWARE VALIDATION.

## 10. Remaining Blockers

| Blocker | Classification | Action Required |
|---------|----------------|-----------------|
| Physical uinput hardware (`/dev/uinput`) unavailable in WSL2 | Physical hardware | Validate on native Linux with `uinput` kernel module loaded |
| Physical Wayland compositor / Hyprland seat integration | Physical hardware + future work | Bind Wayland seat listeners; Hyprland protocol research |
| uinput event-write end-to-end validation | Physical hardware | Run `MAI_INPUT_TEST_UINPUT_WRITE=1 cargo test` on native Linux |
| User permission to open `/dev/uinput` | User permission | Add user to `input` group / udev rules (manual, not automated) |

## 11. Known Limitations

- Gestures are passed through, not translated into uinput events (future work).
- Wayland seat listeners (keyboard/pointer/touch) not yet bound; Wayland input reception
  is a stub returning no events.
- No global physical input observation (by design; a normal Wayland client cannot do this
  and MAI does not implement a keystroke logger).
- Physical validation pending (no `/dev/uinput`, no compositor, no PipeWire in WSL2).

## 12. Next Milestone

After M2.1, prepare the workspace for the remaining M2 audio integration work (PipeWire
backend already exists; remaining audio integration) without prematurely declaring
Milestone 2 complete. Physical uinput/Wayland validation remains a post-M2.1 hardware
validation task.

---

*Report generated: 2026-11-18*
*MAI Milestone 2.1 — Real Linux Input Backend*
*Build Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1*
