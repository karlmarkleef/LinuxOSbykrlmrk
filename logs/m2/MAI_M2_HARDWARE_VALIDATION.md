# MAI M2 — Hardware Validation Preparation Report

## Executive Summary

This report documents reproducible native Linux test procedures for validating the
M2 (Audio & Input) implementation on physical hardware. All tests are
environment-dependent and **skip explicitly** when the required hardware/daemon is
unavailable (e.g. WSL2). Skipped is **never** counted as passed.

**Status: PREPARATION COMPLETE — TESTS NOT YET EXECUTED ON PHYSICAL HARDWARE**

**Auditor:** Principal Systems Engineer  
**Date:** 2026-11-18  
**Target:** Native Linux with PipeWire daemon, `/dev/uinput`, Wayland compositor

## 1. Prerequisites (Native Linux)

| Requirement | Purpose | Check Command |
|-------------|---------|---------------|
| `uinput` kernel module | Virtual input device creation | `lsmod \| grep uinput` |
| `/dev/uinput` device node | uinput backend open/create | `ls -l /dev/uinput` |
| PipeWire daemon | Audio backend connection | `pgrep -a pipewire` |
| PipeWire socket | Client connection | `echo $WAYLAND_DISPLAY` / `pw-cli` |
| Wayland compositor (Hyprland) | Window bridge validation | `pgrep -a Hyprland` |
| User in `input` group | `/dev/uinput` permission | `groups \| grep input` |

## 2. M2.1 — Input Backend Validation

### 2.1.1 uinput Device Creation

**Test:** `uinput_lifecycle_create_destroy` (in `tests/uinput_integration.rs`)

**Procedure:**
1. Confirm `/dev/uinput` exists and is accessible (user in `input` group or appropriate udev rules).
2. Run `cargo test -p mai-input-bridge --test uinput_integration uinput_lifecycle_create_destroy`.
3. Verify: `create_device()` succeeds, `is_created()` returns `true`, `destroy_device()` succeeds, `is_created()` returns `false`, `Drop` does not panic.
4. Verify the device appears in `/proc/bus/input/devices` or via `evtest` / `libinput debug-events`.

**Expected:** Device `MAI-Input` is created and destroyed cleanly.

**Hardware-gated:** Yes — skips when `/dev/uinput` unavailable.

### 2.1.2 Keyboard Event Injection

**Test:** `write_input_event_through_uinput` (with `MAI_INPUT_TEST_UINPUT_WRITE=1`)

**Procedure:**
1. Set `MAI_INPUT_TEST_UINPUT_WRITE=1`.
2. Run `cargo test -p mai-input-bridge --test uinput_integration write_input_event_through_uinput`.
3. Use `evtest /dev/input/eventN` or `libinput debug-events` to observe `KEY_ENTER` press (value 1) and release (value 0).
4. Verify no stuck keys: after release, `evtest` shows no further events.

**Expected:** Key press and release observed through the virtual device.

**Hardware-gated:** Yes — requires `/dev/uinput` + write opt-in.

### 2.1.3 Mouse Event Injection

**Procedure:**
1. Create uinput device with `REL_X`, `REL_Y`, `BTN_LEFT`, `BTN_RIGHT`.
2. Inject `PointerMotion` (REL_X=10, REL_Y=5) and `PointerButtonPress` (BTN_LEFT).
3. Observe relative motion and button press via `evtest`.
4. Inject `PointerButtonRelease` (BTN_LEFT).
5. Verify button release observed.

**Expected:** Mouse motion and button events observed through virtual device.

### 2.1.4 Touch Event Injection

**Procedure:**
1. Create uinput device with `ABS_MT_*`, `BTN_TOUCH`.
2. Inject `TouchDown` (slot 0, tracking ID 0, position 100,200).
3. Inject `TouchMotion` (slot 0, position 150,250).
4. Inject `TouchUp` (slot 0, tracking ID -1).
5. Observe multi-touch slot lifecycle via `evtest`.

**Expected:** Touch down/motion/up observed with correct slot tracking.

### 2.1.5 Device Cleanup / Disconnection

**Procedure:**
1. Create device, inject events.
2. Drop the `AndroidInputHandler` (or call `destroy_device()`).
3. Verify device no longer appears in `/proc/bus/input/devices`.
4. Verify `Drop` does not panic.

**Expected:** Device destroyed cleanly; no leaked fds.

## 3. M2.2 — Audio Backend Validation

### 3.2.1 PipeWire Daemon Connection

**Test:** `pipewire_backend_construction_without_daemon_is_reported` (in `tests/audio_integration.rs`)

**Procedure:**
1. Start PipeWire daemon: `pipewire &` or `systemctl --user start pipewire`.
2. Run `cargo test -p mai-audio-bridge --test audio_integration pipewire_backend_construction_without_daemon_is_reported`.
3. Verify: `PipeWireBackend::new()` succeeds (daemon available) OR returns `PipeWireUnavailable` (no daemon).
4. Verify no fake connection is fabricated.

**Expected:** Honest connection result — success with daemon, `PipeWireUnavailable` without.

**Hardware-gated:** Yes — requires PipeWire daemon.

### 3.2.2 Device Enumeration

**Test:** `pipewire_read_only_integration_when_daemon_available`

**Procedure:**
1. With PipeWire running, call `enumerate_devices()`.
2. Verify: returns list of `AudioDevice` with `media.class` containing `Sink` or `Source`.
3. Verify device `direction` matches `media.class` (`Sink` → Output, `Source` → Input).
4. Call `get_default_device(Output)` and `get_default_device(Input)`.

**Expected:** Real devices enumerated from PipeWire registry; no fabricated devices.

### 3.2.3 Playback Stream

**Procedure (opt-in, writes audio):**
1. Create playback stream: `open_stream(format=F32LE stereo 48kHz, Output)`.
2. Call `start_stream()`.
3. Write silence (zeros) via `write_stream()`.
4. Call `stream_stats()` — verify `bytes_processed` increases.
5. Call `stop_stream()` then `close_stream()`.

**Expected:** Stream created, activated, data written, stats tracked, stream closed.

**Hardware-gated:** Yes — requires PipeWire daemon + write opt-in.

### 3.2.4 Capture Stream

**Procedure:**
1. Create capture stream: `open_stream(format=F32LE stereo 48kHz, Input)`.
2. Call `start_stream()`.
3. Read via `read_stream()` (may return 0 if no capture source).
4. Call `stream_stats()` — verify `bytes_processed`.
5. Call `close_stream()`.

**Expected:** Capture stream created and closed without error.

### 3.2.5 Underrun Tracking

**Procedure:**
1. Create playback stream, start it.
2. Do NOT write any data.
3. Trigger PipeWire `io_changed` callback (PipeWire will request buffers).
4. Call `stream_stats()` — verify `underruns` > 0.

**Expected:** Underruns counted when no data available.

## 4. M2 Wayland Validation

### 4.1 Wayland Connection

**Procedure:**
1. Start a Wayland compositor (e.g. `Hyprland`, `weston`).
2. Set `WAYLAND_DISPLAY` / `WAYLAND_SOCKET`.
3. Run `cargo test -p mai-input-bridge` (unit tests only — Wayland integration tests are stubbed returning no events).
4. Verify: `WaylandInputHandler::new()` returns `WaylandConnectionFailed` when no compositor, or connects successfully when compositor is running.

**Expected:** Honest connection result; no fake polling.

## 5. Test Scripts

### 5.1 Input Validation Script

```bash
#!/bin/bash
# run on native Linux with uinput module loaded
set -e

echo "=== M2.1 Input Validation ==="

# Check prerequisites
if [ ! -c /dev/uinput ]; then
    echo "SKIP: /dev/uinput not available"
    exit 77
fi

# Run uinput lifecycle test (read-only, no event injection)
cargo test -p mai-input-bridge --test uinput_integration uinput_lifecycle_create_destroy

# Run event injection test (writes to host input)
MAI_INPUT_TEST_UINPUT_WRITE=1 cargo test -p mai-input-bridge --test uinput_integration write_input_event_through_uinput

echo "=== M2.1 Input Validation Complete ==="
```

### 5.2 Audio Validation Script

```bash
#!/bin/bash
# run on native Linux with PipeWire daemon running
set -e

echo "=== M2.2 Audio Validation ==="

if ! pgrep -x pipewire > /dev/null; then
    echo "SKIP: PipeWire daemon not running"
    exit 77
fi

# Run read-only integration test
cargo test -p mai-audio-bridge --test audio_integration

echo "=== M2.2 Audio Validation Complete ==="
```

Exit code 77 = "skipped" (test framework convention for skipped tests).

## 6. Expected Results Summary

| Test | Environment | Expected Result |
|------|-------------|-----------------|
| uinput lifecycle | Native + `/dev/uinput` | PASS |
| uinput lifecycle | WSL2 (no `/dev/uinput`) | SKIP (not pass) |
| Event write | Native + write opt-in | PASS |
| Event write | WSL2 | SKIP (not pass) |
| PipeWire connect | Native + daemon | PASS |
| PipeWire connect | WSL2 (no daemon) | `PipeWireUnavailable` (PASS — honest error) |
| Device enumeration | Native + daemon | PASS (real devices) |
| Device enumeration | WSL2 | SKIP (not pass) |

## 7. What Is NOT Validated

- Physical GPU / graphics output (M1.1 deferred).
- Physical audio device playback (speakers/headphones) — PipeWire stream creation is validated, but actual DAC output requires hardware measurement.
- Wayland seat listeners (keyboard/pointer/touch from compositor) — not yet implemented (future work).
- Latency measurements — requires hardware; figures documented as derived, not measured.

## 8. Exit Codes

| Code | Meaning |
|------|---------|
| 0 | All tests passed |
| 77 | All tests skipped (hardware unavailable) — **not a failure** |
| 1 | Test failure |

---

*Report generated: 2026-11-18*  
*MAI M2 Hardware Validation Preparation*
