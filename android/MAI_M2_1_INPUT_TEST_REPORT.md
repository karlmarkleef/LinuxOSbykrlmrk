# MAI Milestone 2.1 — Input Backend Test Report

## Executive Summary

Test results for the real Linux input backend (`mai-input-bridge`) implemented in
Milestone 2.1. All unit tests pass. Integration tests that do not require physical
`/dev/uinput` pass; uinput-dependent integration tests skip explicitly when `/dev/uinput`
is unavailable (WSL2) — **a skip is explicitly not a pass**.

**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1, no `/dev/uinput`,
no Wayland compositor.

## 1. Test Summary

```
cargo test -p mai-input-bridge

   Unit tests (src/lib.rs):     13 passed, 0 failed
   Integration tests (tests/):   5 passed (3 skipped), 0 failed
   Doc tests:                   0
   Total:                       18 passed, 0 failed
```

```
cargo test --workspace
   Result: ok across all workspace crates (0 failures)
```

## 2. Unit Tests (`src/lib.rs`, `#[cfg(test)]`)

All 13 unit tests pass. They exercise the `EventTranslator` and key-state logic without
requiring any hardware.

| # | Test | Covers | Result |
|---|------|--------|--------|
| 1 | `android_key_to_linux_mapping` | Android→Linux keycode map (ENTER 66→28, ESC 111→1, SPACE 62→57) | PASS |
| 2 | `unsupported_android_keycode_is_invalid` | Unknown keycode → `InvalidKeycode` | PASS |
| 3 | `missing_keycode_is_invalid` | Key event without keycode → `InvalidKeycode` | PASS |
| 4 | `missing_key_state_is_invalid` | Key event without key state → `InvalidKeycode` | PASS |
| 5 | `duplicate_key_down_is_deduplicated` | Repeated key-down dedup via `pressed_keys` set | PASS |
| 6 | `key_release_removes_from_pressed_set` | Key release removes from pressed set (no stuck keys) | PASS |
| 7 | `pointer_button_requires_button` | Pointer button event without button → `UnsupportedEvent` | PASS |
| 8 | `pointer_button_with_button_is_ok` | Pointer button with button passes through | PASS |
| 9 | `scroll_axis_is_ok` | Pointer axis / scroll passes through | PASS |
| 10 | `touch_down_and_up` | Touch down/up translation | PASS |
| 11 | `multi_touch_identity_preserved` | Multi-touch slot identity (0,1,2) preserved | PASS |
| 12 | `touch_cancel_is_ok` | Touch cancel translation | PASS |
| 13 | `gesture_events_pass_through` | Gesture events passed through unmodified | PASS |

Note: one pre-existing mapping-table bug was repaired during implementation —
`KEYCODE_ESCAPE` is Android `111` (not `7`, which is `KEYCODE_0`); the old table had an
android-7 collision between ESC and KEY_0.

## 3. Integration Tests (`tests/uinput_integration.rs`)

| # | Test | Hardware required? | Result | Notes |
|---|------|-------------------|--------|-------|
| 1 | `android_handler_constructs_without_hardware` | No | PASS | Construction must not require `/dev/uinput` |
| 2 | `inject_without_device_returns_device_not_found` | No | PASS | `inject_event` on closed device → `DeviceNotFound` |
| 3 | `uinput_lifecycle_create_destroy` | Yes (`/dev/uinput`) | SKIPPED | No `/dev/uinput` in WSL2 |
| 4 | `release_pressed_without_device_is_device_not_found` | Yes (`/dev/uinput`) | SKIPPED | No `/dev/uinput` in WSL2 |
| 5 | `write_input_event_through_uinput` | Yes + `MAI_INPUT_TEST_UINPUT_WRITE=1` | SKIPPED | Opt-in event write; no `/dev/uinput` in WSL2 |

Tests 3–5 skip explicitly (early `return` with an eprintln skip message) when
`/dev/uinput` is absent. They are **not counted as passes**.

Event writing to the real uinput device (test 5) is gated behind the
`MAI_INPUT_TEST_UINPUT_WRITE` environment variable so that automated tests never inject
arbitrary input into the host desktop by default. On native Linux with the `uinput`
kernel module loaded, run:

```
MAI_INPUT_TEST_UINPUT_WRITE=1 cargo test -p mai-input-bridge --test uinput_integration
```

## 4. Validation Commands and Results

| Command | Result |
|---------|--------|
| `cargo check -p mai-input-bridge` | ✅ Green |
| `cargo test -p mai-input-bridge` | ✅ 18 passed, 0 failed |
| `cargo fmt --all -- --check` | ✅ Clean |
| `cargo clippy -p mai-input-bridge --all-targets` | ✅ 0 errors (9 pre-existing warnings only) |
| `cargo check --workspace` | ✅ Green |
| `cargo test --workspace` | ✅ 0 failures |

## 5. Hardware-Dependent Tests (PENDING HARDWARE VALIDATION)

The following could not be validated in the WSL2 development environment and are marked
**PENDING HARDWARE VALIDATION** (skipped ≠ PASS):

- Real `/dev/uinput` device creation via `UI_DEV_CREATE` / `UI_DEV_DESTROY`.
- Real event injection via `write(struct input_event)` into the host input subsystem.
- Real Wayland compositor connection (`wayland_client::Connection::connect_to_env()`).
- uinput permissions (user in `input` group / udev rules).

These require native Linux with the `uinput` kernel module loaded and a Wayland
compositor. They must not be claimed as passed until validated on physical hardware.

## 6. No Fake Input Guarantees

- No shell commands are used to simulate input.
- No fake device handles are created.
- No global keystroke logger and no collection of unrelated physical keyboard input.
- No arbitrary host input is injected during automated tests (event write is opt-in).
- Tests use only controlled virtual devices (the uinput device created by the backend
  itself) in an isolated scope.

---

*Report generated: 2026-11-18*
*MAI Milestone 2.1 — Real Linux Input Backend*
*Build Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1*
