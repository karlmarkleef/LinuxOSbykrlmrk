# MAI M2.2 — Audio Backend Implementation Report

## Executive Summary

This report documents the Milestone 2.2 implementation of the **mai-audio-bridge**
crate, which establishes a real audio integration path between Android
applications and the Linux audio subsystem via PipeWire.

**Status: IMPLEMENTATION COMPLETE — VALIDATION GREEN ON WSL2 ARCH LINUX (PipeWire hardware tests PENDING HARDWARE VALIDATION)**

The real audio integration path `Android Audio API → MAI Audio Bridge → Format Conversion → Buffer Management → PipeWire Backend → Linux Audio System` has been implemented:

- A real **PipeWire backend** (`PipeWireBackend`) owning a long-lived PipeWire
  session (`ThreadLoopRc`, `ContextRc`, `CoreRc`, `RegistryRc`) with retained
  per-stream `StreamRc` instances.
- Real PipeWire device enumeration via the object registry.
- Real stream creation, activation, and buffer I/O via
  `dequeue_buffer()`/`datas_mut()` (playback and capture).
- Real audio format conversion (MAI `SampleFormat`/`ChannelLayout` ↔ spa audio
  format params).
- Explicit error handling, RAII resource ownership (`Drop` destroys loop/context/
  core/streams), and a `Send`/`Sync` backend gated by PipeWire's documented
  `ThreadLoop::lock()` threading contract.
- The PulseAudio backend's infinite-recursion bug was fixed; it remains a
  documented non-functional stub (PipeWire is the primary backend).
- Duplicate `AudioFocusGain`/`AudioFocusResult` definitions consolidated.
- The fake in-memory `AudioStream::write`/`read` buffer simulation was removed
  (no fake playback); real sample I/O goes through `write_stream`/`read_stream`.

No shell commands simulate audio, no fake PipeWire connections are fabricated,
and no synthetic audio is injected into the host during automated tests.

## 1. Implemented Components

| Module | File | Role |
|--------|------|------|
| `lib` | `mai-audio-bridge/src/lib.rs` | Public types (`AudioFormat`, `AudioDevice`, `AudioStream`, `StreamEntryState`, `StreamStats`), `AudioBackend` trait with real stream I/O methods |
| `pipewire_backend` | `mai-audio-bridge/src/pipewire_backend.rs` | Real PipeWire backend (retained loop/core/registry/streams, registry enumeration, buffer I/O) |
| `pulseaudio_backend` | `mai-audio-bridge/src/pulseaudio_backend.rs` | PulseAudio backend (recursion fixed; documented non-functional stub) |
| `android_audio` | `mai-audio-bridge/src/android_audio.rs` | Android audio side (stubs; focus enums now imported from lib) |
| `device` | `mai-audio-bridge/src/device.rs` | `DeviceManager` (in-memory registry, unchanged) |
| `mixer` | `mai-audio-bridge/src/mixer.rs` | `Mixer` (unchanged) |
| `stream` | `mai-audio-bridge/src/stream.rs` | `AudioStreamHandle`/`StreamManager` (unchanged) |

### 1.1 PipeWire backend (`PipeWireBackend`)

Owns a real, long-lived PipeWire session:

- `ThreadLoopRc` — PipeWire main loop on its own internal thread, started via
  `start()`.
- `ContextRc` + `CoreRc` — real connection to the PipeWire daemon
  (`context.connect_rc()`). Fails with `PipeWireUnavailable` when no daemon is
  reachable (e.g. WSL2).
- `RegistryRc` — object registry with a `global` listener that tracks discovered
  audio devices/nodes.
- Per-stream `StreamRc` — retained so streams stay alive beyond `open_stream()`.
- `StreamEntryState` — shared lock-free state (running, bytes processed,
  underruns, overruns, pending PCM queue) shared with the `AudioStream` handle.

All access to loop-associated PipeWire objects is gated by
`thread_loop.lock()` (`ThreadLoopLockGuard`), PipeWire's documented
multi-threading contract. Because the underlying FFI types are not `Send`/`Sync`,
`PipeWireBackend` implements `Send`/`Sync` manually with a documented invariant —
legitimate, documented unsafe, not a shortcut.

`open_stream()` builds a spa `Object(ParamType::Format, 0)` format parameter
(media.type=Audio, subtype=Raw, format/rate/channels), creates a `StreamRc`,
registers an `io_changed` listener, connects with `StreamFlags::AUTOCONNECT`,
and activates via `set_active(true)`.

### 1.2 Stream I/O

- `write_stream(stream_id, data)` — queues PCM frames into the stream's pending
  buffer; the `io_changed` callback (loop thread) drains them into PipeWire
  buffers via `dequeue_buffer()`/`datas_mut()` and sets `chunk.size`.
- `read_stream(stream_id, buffer)` — drains captured PCM frames from the pending
  buffer (filled by the `io_changed` callback from PipeWire-filled buffers).
- `stream_stats`, `start_stream`, `stop_stream`, `close_stream` — lifecycle
  management with underrun/overrun tracking.

### 1.3 Format conversion

`sample_format_to_spa` maps `SampleFormat` (S16LE, S24LE, S32LE, F32LE, F64LE,
U8) → spa `AudioFormat`. `pipewire_spa_format_object` builds the spa format Pod
(`ParamType::Format`, `MediaType::Audio`, `MediaSubtype::Raw`, format/rate/
channels). `AudioFormat::validate()` rejects zero sample rate, channels, or
period size. `AudioFormat::frame_size()` = channels × bytes_per_sample.

## 2. Real Linux APIs Used

| API | Header / crate | Use |
|-----|----------------|-----|
| `pw_thread_loop_new` / `start` / `stop` / `lock` | `pipewire` (ThreadLoopRc) | Main loop on its own thread, threaded access protocol |
| `pw_context_connect` | `pipewire` (ContextRc) | Real PipeWire daemon connection |
| `pw_core_get_registry` | `pipewire` (CoreRc) | Object registry for device enumeration |
| `pw_stream_new` / `connect` / `set_active` / `disconnect` | `pipewire` (StreamRc) | Real stream lifecycle |
| `pw_stream_dequeue_buffer` / buffer drop (queues) | `pipewire` (Stream) | Real buffer hand-off |
| `spa_data.data` / `spa_chunk.size` | `libspa` | PCM sample payload access |
| `spa_pod_builder` / `spa_pod` | `libspa` | Format parameter Pod construction |
| `pw_thread_loop_get_loop` | `pipewire` | Loop access for context creation |

Ioctl/request codes are not used (PipeWire is a userspace socket protocol).
Format parameters are built as spa `Pod` objects, not hardcoded integers.

## 3. Dependency Changes

| Crate | Before | After | Reason |
|-------|--------|-------|--------|
| `cpal` | `"0.15"` | removed | Unused; not part of PipeWire/PulseAudio path |
| `pulse-simple` | `"1"` | removed | Unused; PulseAudio backend remains a documented stub |

No new crates were introduced. `pipewire = "0.10"` and `libspa = "0.10"` (already
present) are used for the real backend.

## 4. Bugs Fixed (in existing code)

| # | Bug | Fix |
|---|-----|-----|
| 1 | `PulseAudioBackend::open_stream` called itself recursively (infinite recursion) | Replaced with a non-recursive local stream creation; documented as non-functional stub |
| 2 | `AudioFocusGain`/`AudioFocusResult` defined twice (lib.rs + android_audio.rs) | Consolidated to lib.rs; android_audio.rs imports them |
| 3 | `AudioStream::write`/`read` simulated playback on an in-memory `Vec<u8>` buffer | Removed fake buffer I/O; real I/O via `AudioBackend::write_stream`/`read_stream` |
| 4 | `AudioStream::get_stats` divided by `buffer.len()` (0 → NaN) when buffer empty | Reworked stats from shared `StreamEntryState` (no division by zero) |

## 5. Dependencies Removed

- `cpal = "0.15"` — declared but never imported; unrelated to PipeWire/PulseAudio.
- `pulse-simple = "1"` — declared but never imported; PulseAudio backend is a stub.

## 6. WSL2 Limitations

- PipeWire **system libraries are installed** (`libpipewire-0.3`, `libpulse`,
  `libpulse-simple`), so the crate compiles on WSL2.
- **No PipeWire daemon runs** in WSL2 → `context.connect_rc()` fails at runtime
  with `PipeWireUnavailable`.
- Integration tests detect this and **skip explicitly** (or assert the error);
  skipped is never counted as passed.
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without
  the daemon.
- Real audio playback/capture cannot be validated in WSL2 → **PENDING HARDWARE VALIDATION**.

## 7. Test Results

| Suite | Result |
|-------|--------|
| Unit tests (`cargo test -p mai-audio-bridge --lib`) | 9 passed, 0 failed |
| Integration tests (`tests/audio_integration.rs`) | 3 passed, 0 failed |
| `cargo check -p mai-audio-bridge` | ✅ Green |
| `cargo fmt --all -- --check` | ✅ Clean |
| `cargo clippy -p mai-audio-bridge --all-targets` | ✅ 0 errors |
| `cargo check --workspace` | ✅ Green |
| `cargo test --workspace` | ✅ 0 failures |
| `cargo clippy --workspace --all-targets` | ✅ 0 errors |

PipeWire-dependent runtime validation is PENDING HARDWARE VALIDATION (no daemon in
WSL2).

## 8. Known Limitations

- PulseAudio backend is a non-functional stub (no real `libpulse` connection);
  PipeWire is the primary backend. Real PulseAudio support is future work.
- Real Android binder/AudioFlinger integration (`AndroidAudio`) remains a stub.
- PipeWire default-node selection (`set_default_device`) is acknowledged but not
  wired to core metadata (DefaultAudioSink/DefaultAudioSource) — future work.
- Latency figures are not claimed without hardware measurement; buffer duration
  is documented as derived from `period_size / sample_rate`.
- Physical PipeWire/ALSA hardware validation pending (no daemon/hardware in WSL2).

## 9. Next Steps

- After M2.2, Milestone 2 (Audio & Input) is complete once M2.1 (input, already
  done) and M2.2 (audio, this report) are both validated. Do not declare
  Milestone 2 complete until physical audio validation is performed on native
  Linux.
- Physical PipeWire validation: run integration tests against a system with a
  running PipeWire daemon and confirm device enumeration + stream I/O.

---

*Report generated: 2026-11-18*  
*MAI Milestone 2.2 — Real Linux Audio Integration*  
*Build Environment: WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1*
