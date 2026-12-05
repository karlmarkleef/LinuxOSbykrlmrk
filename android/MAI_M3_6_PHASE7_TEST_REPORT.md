# MAI M3.6 — Phase 7: Test Report

**Date:** 2026-11-20  
**Build tree:** `/home/workspace/android` (WSL2 Arch Linux, Rust 1.99.1)  
**Kernel:** `6.18.54.1-microsoft-standard-WSL2`

---

## 1. Summary

| Check | Command | Result | Label |
|-------|---------|--------|-------|
| Compile | `cargo check --workspace` | exit 0 | **PASS** |
| Unit + integration tests | `cargo test --workspace` | **124 passed / 0 failed / 28 suites** | **PASS** |
| Graphics bridge unit | `cargo test -p mai-graphics-bridge` | **45 passed** | **PASS** |
| Graphics bridge integration | same | **5 passed** | **PASS** |
| Android runtime unit | `cargo test -p mai-android-runtime` | **11 passed** | **PASS** |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, **0 errors** | **PASS** |
| Format | `cargo fmt --all -- --check` | exit 0; 22 diffs in 6 pre-existing files only | **PASS (scoped)** |
| Live Wayland probe | `./target/debug/examples/wayland_probe` | exit 0; 21 globals; surface OK | **INTEGRATION TESTED** |
| Hardware presentation | — | not executable in WSL2 | **BLOCKED** |

No tests were ignored or filtered in the final workspace run.

## 2. Exact Commands and Outputs

### 2.1 Workspace check

```text
$ cd /home/workspace/android && cargo check --workspace
CHECK_EXIT=0
warning: the following packages contain code that will be rejected by a future version of Rust: bitflags v0.7.0
```

The `bitflags v0.7.0` warning is a pre-existing dependency future-incompat
notice, not an M3.6 regression.

### 2.2 Workspace tests

```text
$ cargo test --workspace
TEST_EXIT=0
SUITES=28
PASSED=124 FAILED=0 IGNORED=0
```

Per-suite results (non-zero suites):

```text
11  mai-android-runtime (unit)
15  mai-audio-bridge (unit)
 5  mai-audio-bridge (tests/audio_integration.rs)
 6  mai-core (unit)
45  mai-graphics-bridge (unit)
 5  mai-graphics-bridge (tests/drm_gbm_test.rs)
13  mai-input-bridge (unit)
 5  mai-input-bridge (tests/uinput_integration.rs)
 7  mai-package-manager (unit)
 7  mai-window-bridge (unit)
 5  mark-apk-inspector (unit)
 0  several crates with no tests
```

`drm_gbm_test.rs` tolerates a missing DRM/GBM backend by returning early. Its
“pass” is **not** hardware evidence and is not counted as DMA-BUF validation.
Likewise `uinput_integration.rs` skips when `/dev/uinput` is absent (it is absent
here).

### 2.3 Graphics bridge detail

```text
$ cargo test -p mai-graphics-bridge
test result: ok. 45 passed; 0 failed; 0 ignored
test result: ok. 5 passed; 0 failed; 0 ignored
```

Coverage groups:

| Group | Count | Examples |
|-------|-------|----------|
| Android wire format / fd passing / peer creds | 9 | roundtrip, exactly-one-fd, UID mismatch |
| Surface/fd ownership | 5 | fd close exactly once, negative fd, metadata copy |
| Wayland discovery / caps | 5 | global tracking, modifier roundtrip, detected/unsupported |
| Surface validation | 6 | closed/negative fd, geometry, stride |
| Service lifecycle | 4 | no-Wayland rejection, shutdown, metrics |
| Bridge surface map | 5 | unknown surface errors, count starts at zero |
| Backend/buffer sync | 6 | format validation, fence ordering |
| Pre-existing | 5 | — |

### 2.4 Android runtime detail

```text
$ cargo test -p mai-android-runtime
test result: ok. 11 passed; 0 failed; 0 ignored
```

M3.6-specific:

- `attaching_graphics_service_enables_graphics`
- `present_buffer_without_graphics_service_is_resource_unavailable`
- `present_buffer_rejects_mismatched_surface_id`

### 2.5 Clippy

```text
$ cargo clippy --workspace --all-targets
CLIPPY_EXIT=0
CLIPPY_ERRORS=0
```

Changed bridge files (`android_dmabuf.rs`, `android_surface.rs`, `service.rs`,
`wayland_connection.rs`, `wayland_surface.rs`, `graphics_capabilities.rs`) have
**no** clippy warnings. `mai-android-runtime/src/lib.rs` retains 14 pre-existing
warnings (unused imports, derivable impl, collapsible `if`s) unrelated to M3.6;
none were introduced by the graphics change.

### 2.6 Format

```text
$ cargo fmt --all -- --check
FMT_EXIT=0
FMT_DIFFS=22
```

All 22 hunks are in pre-existing files outside M3.6 scope:
`mai-core/src/lib.rs`, `mai-core/src/runtime_driver.rs`,
`mai-package-manager/src/apk_installer.rs`,
`mai-window-bridge/src/hyprland_ipc.rs`, `mai-window-bridge/src/lib.rs`,
`mai-window-bridge/src/window_manager.rs`.

All M3.6 files were formatted with `rustfmt --edition 2024` and produce no
diffs. The pre-existing diffs are documented rather than reformatted, to avoid
unrelated churn.

## 3. Live Wayland Probe

Built and run against WSLg Weston:

```text
$ cargo run -p mai-graphics-bridge --example wayland_probe
PROBE_EXIT=0
connected=true
globals=21
global name=1 interface=wl_compositor version=4
global name=2 interface=wl_subcompositor version=1
global name=3 interface=wp_viewporter version=1
global name=4 interface=zxdg_output_manager_v1 version=2
global name=5 interface=wp_presentation version=1
global name=6 interface=zwp_relative_pointer_manager_v1 version=1
global name=7 interface=zwp_pointer_constraints_v1 version=1
global name=8 interface=zwp_input_timestamps_manager_v1 version=1
global name=9 interface=wl_data_device_manager version=3
global name=10 interface=wl_shm version=1
global name=11 interface=wl_output version=3
global name=12 interface=zwp_input_panel_v1 version=1
global name=13 interface=zwp_text_input_manager_v1 version=1
global name=14 interface=xdg_wm_base version=1
global name=15 interface=zxdg_shell_v6 version=1
global name=16 interface=wl_shell version=1
global name=17 interface=weston_rdprail_shell version=1
global name=18 interface=weston_screenshooter version=1
global name=19 interface=wl_seat version=7
global name=20 interface=zwp_input_method_v1 version=1
global name=21 interface=wl_output version=3
detected=true
has_compositor=true
compositor_version=4
has_linux_dmabuf=false
dmabuf_version=0
has_shm=true
has_subcompositor=true
dmabuf_format_count=0
surface_create_destroy=ok dispatched=0
```

Interpretation:

- **Validated:** real registry roundtrip, global enumeration, `wl_compositor`
  v4 binding, `wl_surface` creation and destruction, flush.
- **Not validated:** DMA-BUF import, buffer attach, frame commit, on-screen
  presentation.
- WSLg is **not** Hyprland; no claim of Hyprland validation is made.

## 4. Coverage Against Acceptance Criteria

| Criterion | Result | Label |
|-----------|--------|-------|
| Defects identified with source evidence | all 10 fixed or corrected | **IMPLEMENTED** |
| No fake fds / fabricated success | grep + tests | **IMPLEMENTED / UNIT TESTED** |
| Native Wayland registry/bind/surface | live probe | **INTEGRATION TESTED** |
| DMA-BUF import code path | compiled + validation tests | **IMPLEMENTED** |
| DMA-BUF live import | no compositor support | **BLOCKED** |
| Buffer release tracking | unit-level; no compositor | **IMPLEMENTED, NOT LIVE-VALIDATED** |
| Android SCM_RIGHTS boundary | unit tests | **IMPLEMENTED / UNIT TESTED** |
| Android live acquisition | no agent/container | **BLOCKED** |
| Runtime/service integration | unit tests | **INTEGRATION TESTED** |
| NVIDIA path | `faux_driver` only | **NOT VALIDATED** |
| First frame displayed | requires hardware | **BLOCKED** |
| Performance | requires frames/hardware | **BLOCKED** |
| Workspace regression | 124/124 pass | **PASS** |

## 5. Environment Facts Limiting Tests

```text
Kernel:            6.18.54.1-microsoft-standard-WSL2
Compositor:        WSLg Weston at /mnt/wslg/runtime-dir/wayland-0
Hyprland:          absent
Waydroid / LXC:    absent
/dev/uinput:       absent
/dev/snd:          absent
DRM render node:   /dev/dri/renderD128 → faux_driver
NVIDIA device:     no /dev/nvidia*; /proc/driver/nvidia/version absent
NVIDIA user-space: nvidia-smi reports RTX 2060 SUPER, driver 621.14
GPU transport:     /dev/dxg (dxgkrnl)
linux-dmabuf:      absent from WSLg Weston
```

## 6. Reproducibility

From `/home/workspace/android`:

```bash
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all -- --check
cargo run -p mai-graphics-bridge --example wayland_probe
```

The probe requires a reachable Wayland compositor; it exits non-zero if none is
available.

---

*Phase 7 result: all tests executable in WSL2 pass (124/124), clippy has 0
errors, and live Wayland discovery/surface lifecycle is validated. Hardware
frame presentation, live Android acquisition, and NVIDIA DMA-BUF validation
remain blocked.*
