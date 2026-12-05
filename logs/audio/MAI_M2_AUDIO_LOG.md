# MAI Milestone 2 — PipeWire Audio Backend Run Log

*Artifact for Milestone 2 (Audio) — PipeWire backend implementation*
*Generated: 2026-11-18*

## 1. Environment

- Host: WSL2 Arch Linux (virtualized DRM/audio stack)
- Rust: 1.99.1
- Crate: `mai-audio-bridge`

## 2. Implementation Commands / Checks

| # | Command | Result |
|---|---------|--------|
| 1 | `cargo check -p mai-audio-bridge` | ✅ PASS |
| 2 | `cargo test -p mai-audio-bridge` | ✅ PASS |
| 3 | `cargo fmt -p mai-audio-bridge && cargo fmt --all -- --check` | ✅ PASS |
| 4 | `cargo clippy -p mai-audio-bridge --all-targets` | ✅ 0 errors |
| 5 | `cargo check --workspace` | ✅ PASS |
| 6 | `cargo test --workspace` | ✅ PASS |

## 3. Implementation Notes

- Real PipeWire backend implemented in `mai-audio-bridge/src/pipewire_backend.rs`:
  - MainLoop/Context/Core creation
  - Stream creation with `media.class` / `node.name` properties
  - `AUTOCONNECT` stream connect + activation
- Fixed incorrect SPA dependency: `spa = "0.5"` (Solar Position crate) → `libspa = "0.10"`
  (PipeWire Simple Audio API).

## 4. Open Items

- Real device enumeration via PipeWire registry.
- Stream buffer write/read integration.
- Input injection (uinput/Wayland seat) — Milestone 2 (input portion).
- Audio playback end-to-end on native Linux hardware.

---

*Log created: 2026-11-18*
*MAI Milestone 2 — PipeWire Audio Backend*
