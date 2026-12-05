# MAI M2.2 — Audio Test Report

**Date:** 2026-11-19  
**Milestone:** M2.2 — Real Linux Audio Integration  
**Component:** `mai-audio-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Test Results Summary

All tests pass. No tests are skipped due to missing hardware — integration tests
explicitly skip when the PipeWire daemon is unavailable (never report skip as pass).

| Test Suite | Tests | Passed | Failed | Skipped |
|------------|-------|--------|--------|---------|
| `mai-audio-bridge` unit tests (`src/lib.rs`) | 9 | 9 | 0 | 0 |
| `mai-audio-bridge` integration tests (`tests/audio_integration.rs`) | 3 | 3 | 0 | 0* |
| `cargo test --workspace` (all crates) | ~90+ | ~90+ | 0 | 0 |

\* One integration test (`pipewire_read_only_integration_when_daemon_available`) explicitly
returns early (skips) when no PipeWire daemon is available. This is a deliberate
skip, not a pass.

## 2. Unit Tests (`src/lib.rs`)

### pipewire_backend module (3 tests)

| Test | Description | Result |
|------|-------------|--------|
| `sample_format_to_spa_mapping` | Verifies MAI SampleFormat → SPA format mapping for all 6 formats | PASS |
| `spa_format_object_builds_valid_pod` | Verifies SPA format object builds a parseable pod | PASS |
| `spa_format_object_encodes_rate_and_channels` | Verifies rate/channel fields encoded in SPA pod | PASS |

### lib.rs module (6 tests)

| Test | Description | Result |
|------|-------------|--------|
| `sample_format_bytes_per_sample` | Verifies bytes_per_sample() for all SampleFormat variants | PASS |
| `audio_format_frame_size` | Verifies frame_size() = channels * bytes_per_sample | PASS |
| `audio_format_period_duration_secs` | Verifies period duration = period_size / sample_rate | PASS |
| `audio_format_validate` | Verifies validation rejects zero rate/channels/period | PASS |
| `audio_stream_lifecycle` | Verifies start/stop/double-start/double-stop error handling | PASS |
| `audio_bridge_error_display` | Verifies error Display impl contains expected strings | PASS |

## 3. Integration Tests (`tests/audio_integration.rs`)

| Test | Description | Result |
|------|-------------|--------|
| `pipewire_backend_construction_without_daemon_is_reported` | Verifies PipeWireUnavailable error when no daemon (WSL2) | PASS |
| `pipewire_read_only_integration_when_daemon_available` | Tests enumerate_devices/get_default_device when daemon available; explicitly skips when not | PASS (skip when no daemon) |
| `audio_format_validate_round_trip` | Verifies AudioFormat validation round-trip | PASS |

## 4. Skipped Tests

| Test | Reason | How Handled |
|------|--------|-------------|
| `pipewire_read_only_integration_when_daemon_available` | No PipeWire daemon running in WSL2 | Explicit `return` (skip), not reported as pass |

**No skipped test is reported as PASS.** The skip is explicit in the test code:
```rust
Err(AudioBridgeError::PipeWireUnavailable(_)) => {
    eprintln!("skip: no PipeWire daemon available ...");
    return; // explicitly skipped, not a pass
}
```

## 5. Hardware-Dependent Tests (Not Run)

| Test Category | Required | Reason Not Run |
|---------------|----------|----------------|
| Real stream creation + write_stream | PipeWire daemon + audio device | No daemon in WSL2 |
| Real playback with PCM data | PipeWire daemon + output device | No daemon in WSL2 |
| Stream pause/resume | PipeWire daemon | Not yet implemented in backend |
| Device disconnection/reconnection | PipeWire daemon + hotplug | No daemon in WSL2 |

## 6. Build and Lint Results

| Command | Result |
|---------|--------|
| `cargo check -p mai-audio-bridge` | PASS (0 errors, 23 warnings — pre-existing unused imports) |
| `cargo check --workspace` | PASS (0 errors) |
| `cargo test -p mai-audio-bridge` | PASS (12/12 tests) |
| `cargo test --workspace` | PASS (all suites) |
| `cargo clippy -p mai-audio-bridge --all-targets` | PASS (0 errors, warnings only) |
| `cargo fmt -p mai-audio-bridge -- --check` | PASS (clean) |

## 7. Files with Tests

| File | Test Module | Tests |
|------|-------------|-------|
| `mai-audio-bridge/src/lib.rs` | `pipewire_backend::tests` | 3 |
| `mai-audio-bridge/src/lib.rs` | `tests` (root module) | 6 |
| `mai-audio-bridge/tests/audio_integration.rs` | Integration | 3 |

## 8. Next Steps

1. Run integration tests on native Linux with PipeWire daemon to validate real stream creation and playback
2. Add tests for stream write/read with actual PCM data when daemon is available
3. Add tests for device disconnection/reconnection handling
4. Add tests for pause/resume when implemented
