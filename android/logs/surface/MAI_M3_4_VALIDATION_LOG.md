# MAI M3.4 — Real Android Surface Presentation Log

**Date:** 2026-11-19  
**Milestone:** M3.4 — Real Android Surface Presentation  
**Phase:** 6 — Hardware Validation Log  
**Component:** `mai-graphics-bridge`, `mai-window-bridge`, `mai-android-runtime`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

---

## 1. Phase 6 — Hardware Validation Log

### 1.1 Purpose

Record the exact commands executed, outputs observed, and failures encountered
while attempting M3.4 Phase 6 hardware validation.

### 1.2 Commands executed (all under `wsl -d MarkLinuxArchBuild`)

```
# Compositor / session availability
which hyprland hyprctl
pgrep -a Hyprland
ps aux | grep -i hypr
ls -la /run/user/*/hypr/

# Wayland socket listener probe
exec 3<>/mnt/wslg/runtime-dir/wayland-0

# Android runtime availability
which waydroid lxc lxc-attach adb am

# PipeWire / audio / input
pgrep pipewire; pgrep pipewire-pulse
ls -la /dev/snd /dev/uinput
which pipewire pw-cli

# NVIDIA driver / GPU state
lsmod | grep -i nvidia
nvidia-smi

# DRM render node probe
python3 -c "import os; fd=os.open('/dev/dri/renderD128', os.O_RDWR); print('RENDERFD_OPEN_OK'); os.close(fd)"
```

### 1.3 Observed outputs

| Check | Result |
|-------|--------|
| `which hyprland hyprctl` | not found (UNAVAILABLE) |
| Hyprland process | none running (UNAVAILABLE) |
| `/run/user/*/hypr/` | absent (UNAVAILABLE) |
| Wayland socket `wayland-0` | present (`srwxrwxrwx ... wayland-0`) but **no listener** — `exec 3<>` failed with connection error (BLOCKED) |
| Waydroid/LXC/ADB | not found (UNAVAILABLE) |
| PipeWire daemon | not running (UNAVAILABLE) |
| `/dev/snd`, `/dev/uinput` | absent (UNAVAILABLE) |
| NVIDIA module `nvidia` in `lsmod` | empty (no module loaded in WSL2) |
| `nvidia-smi` | OK — RTX 2060 Super, 8 GB VRAM, KMD 621.14 / UMD 13.5 |
| DRM render node `/dev/dri/renderD128` | openable (`RENDERFD_OPEN_OK`) |

### 1.4 Validation matrix status

| # | Validation item | Executed | Result |
|---|------------------|----------|--------|
| 1 | Hyprland starts successfully | NO | BLOCKED (binary absent) |
| 2 | Wayland connection succeeds | NO | BLOCKED (no listener) |
| 3 | DMA-BUF protocol available | NO | BLOCKED (no compositor) |
| 4 | Android runtime starts | NO | BLOCKED (no container runtime) |
| 5 | Real Android application starts | NO | BLOCKED (no runtime) |
| 6 | Real DMA-BUF acquired | NO | BLOCKED (no runtime) |
| 7 | MAI imports buffer | NO | BLOCKED (dependent) |
| 8 | Surface appears in Hyprland | NO | BLOCKED (dependent) |
| 9 | Frames update continuously | NO | BLOCKED (dependent) |
| 10 | Resize works | NO | BLOCKED (dependent) |
| 11 | Surface teardown works | NO | BLOCKED (dependent) |
| 12 | No resource leaks on repeat cycles | NO | BLOCKED (dependent) |

**Hardware validation verdict: NOT PERFORMED.**

No simulated, mocked, screenshot-based, or benchmark-derived validation was
produced.

### 1.5 Phase 6 log conclusion

The Phase 6 hardware validation gate could not be passed in the current
execution environment (WSL2 virtualized Linux). The honest result is recorded
here and in `MAI_M3_4_FINAL_VALIDATION_REPORT.md`.

---

## 2. Phase 3 — Implementation Log (for reference)

Commands executed (all under `wsl -d MarkLinuxArchBuild`):

```
cp .../lib.rs /home/workspace/android/mai-graphics-bridge/src/lib.rs
cp .../wayland_connection.rs /home/workspace/android/mai-graphics-bridge/src/wayland_connection.rs
cargo check -p mai-graphics-bridge     → PASS (after fixing detach(&mut self))
cargo test -p mai-graphics-bridge      → 19 unit + 5 integration PASS
cargo clippy -p mai-graphics-bridge --all-targets → 0 errors
cargo fmt -p mai-graphics-bridge -p mai-android-runtime -- --check → CLEAN
cp .../lib.rs /mnt/h/LinuxOSbykrlmrk/android/mai-graphics-bridge/src/lib.rs
cp .../wayland_connection.rs /mnt/h/LinuxOSbykrlmrk/android/mai-graphics-bridge/src/wayland_connection.rs
```

### 2.1 Changes implemented (M3.4 Phase 3)

| Change | File | Detail |
|--------|------|--------|
| New module | `mai-graphics-bridge/src/wayland_connection.rs` | `WaylandConnection` (real `Connection::connect_to_env`), `WaylandConnectionFailed`, `is_connected`, `connection`, `detach`, `Default` |
| Error variant | `mai-graphics-bridge/src/lib.rs` | `WaylandConnectionFailed(String)` |
| Bridge field | `mai-graphics-bridge/src/lib.rs` | `wayland_connection: Option<WaylandConnection>` |
| Bridge API | `mai-graphics-bridge/src/lib.rs` | `set_wayland_connection`, `wayland_connection_connected` |

## 3. Phase 7 — Regression Log (summary)

```
cargo check --workspace        → PASS (0 errors)
cargo test --workspace         → 28 suites OK / 0 FAILED (95 tests passed)
cargo clippy --workspace --all-targets → 0 errors
cargo fmt --all -- --check     → DIFFS ONLY in pre-existing unrelated crates
```

## 4. Honest Status

- M3.4 Phase 6 hardware validation: **NOT PERFORMED** — blocked by environment.
- M3.4 Phase 7 regression: **PASS** (no M3.4 regressions).
- M3.4 milestone status: **PARTIALLY IMPLEMENTED**.
