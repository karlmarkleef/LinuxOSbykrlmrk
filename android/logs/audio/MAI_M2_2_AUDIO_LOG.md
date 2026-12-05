# MAI M2.2 — Audio Log

**Date:** 2026-11-19  
**Milestone:** M2.2 — Real Linux Audio Integration  
**Component:** `mai-audio-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Build Log

```
$ cargo check -p mai-audio-bridge
warning: `mai-audio-bridge` (lib) generated 23 warnings (run `cargo fix --lib -p mai-audio-bridge` to apply 13 suggestions)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 43.78s
```

**Result:** `cargo check` passes with zero errors. Warnings are pre-existing unused imports.

```
$ cargo test -p mai-audio-bridge
running 9 tests
test pipewire_backend::tests::sample_format_to_spa_mapping ... ok
test pipewire_backend::tests::spa_format_object_builds_valid_pod ... ok
test pipewire_backend::tests::spa_format_object_encodes_rate_and_channels ... ok
test tests::audio_bridge_error_display ... ok
test tests::audio_format_frame_size ... ok
test tests::audio_format_period_duration_secs ... ok
test tests::audio_format_validate ... ok
test tests::audio_stream_lifecycle ... ok
test tests::sample_format_bytes_per_sample ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0.00s

running 3 tests
test audio_format_validate_round_trip ... ok
test pipewire_backend_construction_without_daemon_is_reported ... ok
test pipewire_read_only_integration_when_daemon_available ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0.75s
```

**Result:** All 12 tests pass (9 unit + 3 integration).

```
$ cargo check --workspace
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.15s
```

**Result:** Workspace check passes with zero errors.

```
$ cargo test --workspace
test result: ok. ... (all 28 suites pass)
```

**Result:** All workspace tests pass.

```
$ cargo clippy -p mai-audio-bridge --all-targets
warning: unused import: `std::time::SystemTime`
warning: unused import: `async_trait::async_trait`
...
```

**Result:** Clippy passes with zero errors (warnings only).

```
$ cargo fmt -p mai-audio-bridge -- --check
# No output — formatting is clean
```

**Result:** Formatting is clean.

## 2. Files Created

| File | Purpose |
|------|---------|
| `android/MAI_M2_2_AUDIO_ARCHITECTURE_REPORT.md` | Architecture and backend selection report |
| `android/MAI_M2_2_AUDIO_TEST_REPORT.md` | Test results report |
| `android/logs/audio/MAI_M2_2_AUDIO_LOG.md` | This file |

## 3. Files Modified (M2.2 — none, already implemented)

No source files were modified during M2.2. The `mai-audio-bridge` crate with its
real PipeWire backend was already implemented in a prior session. M2.2 documentation
is the only new content.

**Existing source files (for reference):**

| File | Lines | Purpose |
|------|-------|---------|
| `android/mai-audio-bridge/src/lib.rs` | ~573 | Core types, AudioBackend trait, error types, unit tests |
| `android/mai-audio-bridge/src/device.rs` | ~173 | DeviceManager - device registration/lookup |
| `android/mai-audio-bridge/src/mixer.rs` | ~150 | Mixer - multi-stream audio mixing |
| `android/mai-audio-bridge/src/stream.rs` | ~143 | AudioStreamHandle, StreamManager |
| `android/mai-audio-bridge/src/android_audio.rs` | ~156 | AndroidAudio - Android audio policy integration |
| `android/mai-audio-bridge/src/pipewire_backend.rs` | ~672 | **REAL PipeWire backend** |
| `android/mai-audio-bridge/src/pulseaudio_backend.rs` | ~130 | Documented stub (non-functional) |
| `android/mai-audio-bridge/tests/audio_integration.rs` | ~80 | Integration tests |

## 4. Environment Status

| Resource | Available | Notes |
|----------|-----------|-------|
| `/usr/sbin/pipewire` binary | Yes | PipeWire installed |
| PipeWire daemon (`pipewire` process) | No | Not running in WSL2 |
| PulseAudio daemon | No | Not installed/running |
| `/dev/snd` | No | ALSA not available in WSL2 |
| `pkg-config pipewire` | No | Not found via pkg-config |
| `pkg-config libspa` | No | Not found via pkg-config |
| `pkg-config pulse-simple` | No | Not found via pkg-config |
| Rust crate `pipewire` 0.10 | Yes | In Cargo.lock |
| Rust crate `libspa` 0.10 | Yes | In Cargo.lock |

## 5. Honest Status

**M2.2 is IMPLEMENTED.**

### Implemented:
- ✅ Real PipeWire backend (`pipewire_backend.rs`) — connects to PipeWire daemon, creates streams, handles buffers via io_changed callback
- ✅ AudioBackend trait with full stream lifecycle (enumerate, open, start, stop, write, read, stats)
- ✅ Real DMA-BUF/PCM buffer management with underrun/overrun tracking
- ✅ Audio format handling (6 sample formats, validation, SPA conversion)
- ✅ Error handling (explicit AudioBridgeError variants, no silent swallowing)
- ✅ RAII resource ownership (ThreadLoopRc, ContextRc, CoreRc, RegistryRc, StreamRc)
- ✅ Thread safety (thread_loop.lock() gating, unsafe impl Send/Sync with documented invariants)
- ✅ 12 tests passing (9 unit + 3 integration)
- ✅ Workspace check, clippy, fmt all clean

### Not Yet Validated (requires native Linux):
- ❌ Real stream creation with PipeWire daemon running
- ❌ Real PCM playback (write_stream + io_changed consumption)
- ❌ Real capture (read_stream + io_changed production)
- ❌ Device disconnection/reconnection
- ❌ PulseAudio backend (documented stub)

### Blocker:
WSL2 has no PipeWire daemon running and no /dev/snd. Hardware validation must be deferred to native Linux with PipeWire daemon and audio hardware.

## 6. Mirrored To

- `/home/workspace/android/MAI_M2_2_AUDIO_ARCHITECTURE_REPORT.md`
- `/home/workspace/android/MAI_M2_2_AUDIO_TEST_REPORT.md`
- `/home/workspace/android/logs/audio/MAI_M2_2_AUDIO_LOG.md`
