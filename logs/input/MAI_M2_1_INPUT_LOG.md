# MAI M2.1 Input Backend — Implementation Log

Date: 2026-11-18
Milestone: M2.1 — Real Linux Input Backend (mai-input-bridge)
Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1
Build tree: /home/workspace/android (source synced from /mnt/h/LinuxOSbykrlmrk/android)

## Objective

Replace the mai-input-bridge stubs with a real Linux input backend implementing the
path `AndroidInput → Input Translation → Linux Input Backend` (keyboard, mouse, scroll,
touch, multi-touch, key down/up sync, cancellation/cleanup), backed by real uinput.

## Work Performed

### 2026-11-18 — Source code audit (Step 1)
- Audited `mai-input-bridge`: Cargo.toml, lib.rs, android_input.rs (uinput WIP skeleton),
  event_translator.rs (duplicate translator), wayland_input.rs (stub), Cargo.toml.
- Confirmed `event_translator.rs` is a dead duplicate (only referenced by its own `pub
  mod`); canonical `EventTranslator` lives in lib.rs.
- Confirmed no other workspace crate references `event_translator`.
- Checked uinput header (`/usr/include/linux/uinput.h`, `/usr/include/linux/input.h`):
  `UI_DEV_CREATE`/`UI_DEV_DESTROY` are `_IO` (no argument); `UI_DEV_SETUP` supersedes
  the old `uinput_user_dev` write() method; modern path is set-bit ioctls +
  `UI_ABS_SETUP` + `UI_DEV_SETUP` + `UI_DEV_CREATE`, then `write(input_event)`.
- Confirmed nix 0.28 `ioctl` feature is NOT enabled; wayland-client 0.30 exposes
  `Connection::connect_to_env()`.

### 2026-11-18 — Implementation (Steps 2, 4, 5)
- Rewrote `android_input.rs`: real `AndroidInputHandler` with `OwnedFd` RAII,
  `open_device()`, `create_device()` (UI_SET_*BIT, UI_ABS_SETUP, UI_DEV_SETUP,
  UI_DEV_CREATE), `inject_event()` (write struct input_event + SYN_REPORT),
  `release_pressed()`, `destroy_device()`, `Drop` cleanup. Ioctl request numbers
  computed via the Linux asm/ioctl.h encoding with size = size_of<T>().
- Reworked `lib.rs`:
  - `AndroidInput` now holds `Mutex<AndroidInputHandler>`; `inject()` lazily creates
    the device on first use (construction works without /dev/uinput).
  - `InputBridge::inject_event()` calls `translate_android_to_linux()` then delegates
    to the uinput backend.
  - `InputBridge::stop()` releases pressed keys/buttons and destroys the device.
  - `WaylandInputHandler::new()` attempts a real Wayland connection
    (`Connection::connect_to_env()`), returns `WaylandConnectionFailed` on failure;
    `WaylandInput` degrades gracefully (no fake connection/polling).
  - `EventTranslator` key_map expanded to the full evdev↔Android table (~100 entries)
    with pressed_keys tracking; repaired `KEYCODE_ESCAPE` (111, not 7).
  - Removed the duplicate `event_translator.rs` module and its `pub mod` declaration.
- Reworked `wayland_input.rs`: real connection attempt, `WaylandConnectionFailed` error,
  no fake polling.
- Extended `InputBridgeError` variants were already present (DeviceNotFound,
  UnsupportedEvent, InvalidKeycode, DeviceInitializationFailed, EventWriteFailed,
  WaylandConnectionFailed, UnsupportedProtocol, DeviceDisconnected, PermissionDenied).

### 2026-11-18 — Tests (Step 6)
- Added 13 unit tests in `src/lib.rs` (key mapping, invalid keycode/missing fields,
  key-down dedup, key release, pointer button, scroll, touch, multi-touch identity,
  touch cancel, gesture pass-through).
- Added `tests/uinput_integration.rs` with 5 integration tests (handler construction
  without hardware, DeviceNotFound on closed device, uinput lifecycle, release without
  device, opt-in event write). uinput-dependent tests skip when `/dev/uinput` is absent.

## Validation Results

| Command | Result |
|---------|--------|
| cargo check -p mai-input-bridge | Green (9 pre-existing warnings, 0 errors) |
| cargo test -p mai-input-bridge | 18 passed, 0 failed (13 unit + 5 integration) |
| cargo fmt --all -- --check | Clean |
| cargo clippy -p mai-input-bridge --all-targets | 0 errors (pre-existing warnings only) |
| cargo check --workspace | Green |
| cargo test --workspace | 0 failures across all crates |

uinput-dependent integration tests skip in WSL2 (no /dev/uinput); skipped ≠ PASS.
Event-write validation is PENDING HARDWARE VALIDATION.

## Deliverables Written

- android/MAI_M2_1_INPUT_BACKEND_REPORT.md
- android/MAI_M2_1_INPUT_TEST_REPORT.md
- logs/input/MAI_M2_1_INPUT_LOG.md (this file)

## Blockers

- No `/dev/uinput`, no Wayland compositor, no PipeWire daemon in WSL2 → physical
  uinput/Wayland validation pending (native Linux required).
- uinput permissions require user in `input` group / udev rules (manual, not automated).

## Next Steps

- After M2.1, prepare workspace for remaining M2 audio integration work without
  prematurely declaring Milestone 2 complete.
- Physical uinput validation on native Linux (MAI_INPUT_TEST_UINPUT_WRITE=1).
- Wayland seat listener binding (keyboard/pointer/touch) — future work.
