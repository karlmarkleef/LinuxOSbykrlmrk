# MAI M3.6 — Phase 0: Baseline Audit

**Date:** 2026-11-20  
**Milestone:** M3.6 — Root-Cause Fix, Native Wayland/DMA-BUF Integration & Hardware Validation  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`, `mai-window-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1  

---

## 1. Verified Repository Baseline

- Workspace root: `android/` (12 crates). Graphics deps: `wayland-client 0.30.2`,
  `wayland-protocols 0.30.1` (features `unstable`,`client`), `wayland-backend 0.3`,
  `gbm 0.11`, `drm 0.1`, `drm-fourcc 2`, `khronos-egl`, `ash 0.37`.
- Build tree: `/home/workspace/android` (native build); primary tree:
  `/mnt/h/LinuxOSbykrlmrk/android` (git + deliverables).
- Last full regression (M3.5 Phase 7): check PASS; 28 suites ok / 0 failed;
  clippy 0 errors; fmt diffs pre-existing in `mai-core`, `mai-package-manager`,
  `mai-window-bridge` only.

## 2. Verified Defects (line-level evidence)

| # | Defect | Evidence |
|---|--------|----------|
| 1 | `WaylandSurface` derives `Clone` and owns a raw DMA-BUF fd via `AndroidSurface` | `wayland_surface.rs:71` (`#[derive(Clone)]`), `:152` (`android_surface.clone()`) |
| 2 | Manual `Drop for WaylandSurface` sends no destructor requests. **Correction (verified in Phase 1):** the M3.5 claim that a manual `Drop` suppresses field drops is false; `wayland-client` 0.30 proxies simply have no `Drop` impl, so `destroy()` is never sent unless called explicitly | `wayland_surface.rs:208-214`; wayland-client 0.30.2 docs |
| 3 | Bridge clones `WaylandSurface` out of the map for read-only operations (extra fd-owning clones) | `lib.rs:417`, `lib.rs:441` |
| 4 | `WaylandConnection` stored on the bridge but never consumed by the surface path | `lib.rs:138`, `:319-329` vs `:336-359` |
| 5 | Capability detection hardcoded (`has_drm=false`, `has_linux_dmabuf=false`, version 0) | `graphics_capabilities.rs:185-191` |
| 6 | No registry discovery, no global binding, no roundtrip, no flush on commit | absent in all audited modules |
| 7 | AndroidSurface `Clone` on fd owner + unconditional `close(-1)` on dummy tests | `android_surface.rs:25`, `:141-146` |
| 8 | No event/error handling for protocol errors or connection loss | absent |

## 3. Confirmed Working (do not rewrite)

- Real DMA-BUF protocol calls in `WaylandSurface::new_dmabuf` (create_params/add/create_immed).
- `submit_frame` damage-before-attach/commit ordering (M3.3 fix).
- `destroy_all_wayland_surfaces` + `stop()` teardown wiring.
- Monotonic graphics surface ID reservation in `mai-android-runtime`.
- SyncFd/SyncObj primitives (`buffer_sync.rs`).

## 4. Baseline Test Inventory

`cargo test -p mai-graphics-bridge`: 19 unit + 5 integration (all pass, M3.5 run).
Workspace: 95 tests across 28 suites (all pass).

## 5. Environment Blocker (verified, refined)

WSL2 (`6.18.54.1-microsoft-standard-WSL2`), no Waydroid/LXC, no Hyprland, no
`/dev/uinput`, no `/dev/snd` → hardware validation remains blocked.

Two corrections to the initial assumption:

1. A **WSLg Weston compositor is reachable** at `/mnt/wslg/runtime-dir/wayland-0`
   (`WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir`). Real
   registry discovery, `wl_compositor` binding and `wl_surface` create/destroy
   were validated against it (Phase 2/7).
2. WSLg Weston advertises **no `zwp_linux_dmabuf_v1`** (probe: 21 globals,
   `has_linux_dmabuf=false`, 0 formats), and `/dev/dri/renderD128` is driven by
   `faux_driver`, not `nvidia-drm`. The DMA-BUF frame path therefore cannot be
   validated here.

All M3.6 implementation proceeds to the maximum testable extent in this environment.

## 6. M3.6 Scope Established

1. Fix resource lifecycle (Clone/Drop/fd ownership).
2. Real registry discovery + capability states (Unknown/Detected).
3. Connection consumed by surface creation path.
4. DMA-BUF fd validation, flush-on-commit, structured errors.
5. Tests for ownership/fd/capability logic.
6. Honest hardware status: BLOCKED / NOT PERFORMED.

---

## 7. Final Verification Addendum (2026-11-20)

- M3.6 final workspace result: **124 tests passed, 0 failed, 28 suites**.
- `mai-graphics-bridge`: **45 unit + 5 integration** tests passed.
- `mai-android-runtime`: **11 unit** tests passed.
- Clippy workspace: **0 errors**; changed bridge/runtime files add no new warnings.
- Live WSLg probe: 21 globals, compositor v4, `wl_surface` create/destroy OK,
  `zwp_linux_dmabuf_v1` absent.
- Hardware validation (Hyprland + Waydroid + NVIDIA DMA-BUF): **NOT PERFORMED**.

*Baseline recorded. Proceeding to Phase 1 root-cause fixes.*
