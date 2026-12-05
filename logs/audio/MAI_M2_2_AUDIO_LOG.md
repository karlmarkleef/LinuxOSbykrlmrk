# MAI M2.2 Audio Backend — Implementation Log

Date: 2026-11-18
Milestone: M2.2 — Real Linux Audio Integration (mai-audio-bridge)
Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1
Build tree: /home/workspace/android (source synced from /mnt/h/LinuxOSbykrlmrk/android)

## Objective

Establish a real audio integration path between Android applications and the
Linux audio subsystem via PipeWire as the primary backend:
Android Audio API → MAI Audio Bridge → Format Conversion → Buffer Management →
PipeWire Backend → Linux Audio System.

## Work Performed

### 2026-11-18 — Phase 1: Codebase audit
- Audited `mai-audio-bridge`: Cargo.toml, lib.rs, android_audio.rs, device.rs,
  mixer.rs, pipewire_backend.rs, pulseaudio_backend.rs, stream.rs.
- Confirmed legacy `android/audio-bridge/` (only a README, not part of the
  Cargo workspace) is not built.
- Identified gaps:
  - PipeWire stream objects (MainLoopBox/ContextBox/CoreBox/StreamBox) dropped
    immediately in `create_stream()` → stream destroyed right after creation.
  - `enumerate_devices()` reads an empty in-memory map; no real registry
    enumeration.
  - `get_default_device()` hardcoded.
  - No buffer I/O (no `dequeue_buffer`/`datas_mut`); `AudioStream::write/read`
    simulated on a `Vec<u8>` (fake playback).
  - No `SampleFormat` ↔ spa format mapping.
  - `PulseAudioBackend::open_stream` called itself recursively (infinite
    recursion).
  - `AudioFocusGain`/`AudioFocusResult` duplicated in lib.rs and android_audio.rs.
  - `cpal = "0.15"` and `pulse-simple = "1"` declared but never imported.
  - 0 unit tests.
- Confirmed PipeWire system libs installed (`libpipewire-0.3`, `libpulse`,
  `libpulse-simple`) but no PipeWire daemon running (`pgrep pipewire` empty).
- Confirmed available crate versions: pipewire 0.10.1, libspa 0.10.1,
  pipewire-sys 0.10.1, libspa-sys 0.10.1.
- Examined the pipewire-0.10.1 API: `ThreadLoopRc`/`ContextRc`/`CoreRc`/
  `RegistryRc`/`StreamRc` (Rc-based, not Send/Sync), `ThreadLoop::lock()`
  threading contract, `StreamBox::dequeue_buffer`/`Buffer::datas_mut`,
  registry `GlobalObject`/`ObjectType`, spa `Builder`/`Pod`/`builder_add!`,
  `ParamType::Format`, `MediaType::Audio`, `MediaSubtype::Raw`,
  `FormatProperties::*`, `libspa::param::audio::AudioFormat`.
- Wrote `android/MAI_M2_2_AUDIO_AUDIT.md`.

### 2026-11-18 — Phase 2: Architecture
- Wrote `android/MAI_M2_2_AUDIO_ARCHITECTURE.md` documenting the pipeline,
  component responsibilities, threading model (lock-guard discipline + manual
  Send/Sync), error handling, WSL2 considerations, and files.

### 2026-11-18 — Phase 3: Implementation
- Reworked `lib.rs`:
  - Replaced the fake-buffer `AudioStream` with `StreamEntryState` (shared,
    lock-free state) + `AudioStream` handle (no fake write/read buffer;
    real I/O via backend).
  - Added `SampleFormat::bytes_per_sample()`, `AudioFormat::frame_size()`,
    `AudioFormat::period_duration_secs()`, `AudioFormat::validate()`.
  - Changed `AudioBackend` trait to return `AudioBridgeResult` and added
    `write_stream`/`read_stream`/`stream_stats`/`start_stream`/`stop_stream`
    with default stub implementations.
  - Consolidated `AudioFocusGain`/`AudioFocusResult` (defined once in lib.rs).
  - Re-exported `PipeWireBackend` and `PulseAudioBackend` at crate root.
- Rewrote `pipewire_backend.rs`:
  - Real `PipeWireBackend` owning `ThreadLoopRc`, `ContextRc`, `CoreRc`,
    `RegistryRc`, and retained per-stream `StreamRc`.
  - `new()` connects to the PipeWire daemon; fails with `PipeWireUnavailable`
    when no daemon (WSL2).
  - `open_stream()` builds a spa format Pod, creates/activates a retained
    stream, registers an `io_changed` listener.
  - `write_stream`/`read_stream` do real PCM queue drain/fill via
    `dequeue_buffer`/`datas_mut()`/`chunk.size`.
  - `enumerate_devices()` reads the registry-tracked device map.
  - `Drop` stops the loop and destroys objects (RAII).
  - Manual `unsafe impl Send/Sync` with documented lock discipline.
  - Fixed `ObjectType` visibility by comparing `global.type_.to_str()` strings.
- Fixed `pulseaudio_backend.rs`: removed infinite recursion; documented stub.
- Fixed `android_audio.rs`: removed duplicate focus enums, import from lib.rs.
- Removed unused deps `cpal` and `pulse-simple` from Cargo.toml.

### 2026-11-18 — Phase 4: Integration
- `AudioBackend` trait preserved (no breaking change to other crates; no other
  workspace crate uses mai-audio-bridge types).
- M2.1 (input) untouched; audio and input subsystems remain independent.
- MAI session lifecycle integration left for future work (stream lifecycle
  methods `start_stream`/`stop_stream`/`close_stream` exist on the backend).

### 2026-11-18 — Phase 5: Testing
- Added 6 unit tests in `src/lib.rs` (format bytes/frame size/period
  duration/validation, stream lifecycle, error display).
- Added 3 unit tests in `src/pipewire_backend.rs` (format mapping, spa Pod
  build validity, rate/channel encoding).
- Added `tests/audio_integration.rs` with 3 integration tests (PipeWireUnavailable
  error path, read-only daemon-gated enumeration, format validate round-trip).
- No test writes audio to the host; daemon-dependent tests skip explicitly.

### 2026-11-18 — Validation

| Command | Result |
|---------|--------|
| cargo check -p mai-audio-bridge | Green (0 errors) |
| cargo test -p mai-audio-bridge | 12 passed, 0 failed |
| cargo fmt --all -- --check | Clean |
| cargo clippy -p mai-audio-bridge --all-targets | 0 errors |
| cargo check --workspace | Green |
| cargo test --workspace | 0 failures |
| cargo clippy --workspace --all-targets | 0 errors |

PipeWire hardware validation is PENDING (no daemon in WSL2).

## Deliverables Written

- android/MAI_M2_2_AUDIO_AUDIT.md
- android/MAI_M2_2_AUDIO_ARCHITECTURE.md
- android/MAI_M2_2_AUDIO_BACKEND_REPORT.md
- android/MAI_M2_2_AUDIO_TEST_REPORT.md
- logs/audio/MAI_M2_2_AUDIO_LOG.md (this file)

## Blockers

- No PipeWire daemon in WSL2 → real PipeWire stream/enumeration validation
  pending (native Linux required).
- Real Android binder/AudioFlinger integration pending.
- PulseAudio real backend pending (stub remains).

## Next Steps

- After M2.2, do not declare Milestone 2 complete until physical audio
  validation is performed on native Linux with a running PipeWire daemon.
- Remaining M2 work: physical audio validation + any outstanding input
  (M2.1) physical validation.
