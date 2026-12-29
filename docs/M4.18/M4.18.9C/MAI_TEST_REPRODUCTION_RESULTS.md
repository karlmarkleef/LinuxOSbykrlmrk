# M4.18.9C — MAI Test Reproduction Results

**Project:** Mark Linux / LEOS
**Workspace:** `H:\LinuxOSbykrlmrk\android`
**Audit date:** 2026-12-07
**Command:**
```bash
cd /mnt/h/LinuxOSbykrlmrk/android
source "$HOME/.cargo/env"
cargo test --lib --workspace --offline
```
**Output captured to:**
`C:\Users\Admin\AppData\Local\Temp\opencode\mai_test.out`
(WSL: `/mnt/c/Users/Admin/AppData/Local/Temp/opencode/mai_test.out`)
**Toolchain:** `rustc 1.89.0 (29483883e 2025-08-04)`; `cargo 1.89.0 (c24e10642 2025-06-23)`
**Result:** **149 passed, 0 failed, 0 ignored, exit 0**
**Verdict:** **Test suite VERIFIED PASS (149/149); the 9B “140/140” total is
FAILED; the “Format PASS” claim is FAILED; integration is UNVERIFIED.**

---

## 1. Fresh Test Result

The fresh run completed successfully:

```
test result: ok. 149 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Exit code: **0**. Output file size: 106,331 bytes; mtime 2026-12-07 19:52:57
host local (12:52:57Z).

### 1.1 Per-crate counts

| Crate | Tests | Passed | Failed | Ignored |
|-------|-------|--------|--------|---------|
| `mai_android_platform` | 0 | 0 | 0 | 0 |
| `mai_android_runtime` | 11 | 11 | 0 | 0 |
| `mai_audio_bridge` | 15 | 15 | 0 | 0 |
| `mai_clipboard_bridge` | 0 | 0 | 0 | 0 |
| `mai_core` | 21 | 21 | 0 | 0 |
| `mai_graphics_bridge` | 63 | 63 | 0 | 0 |
| `mai_input_bridge` | 13 | 13 | 0 | 0 |
| `mai_notification_bridge` | 0 | 0 | 0 | 0 |
| `mai_package_manager` | 10 | 10 | 0 | 0 |
| `mai_security_manager` | 0 | 0 | 0 | 0 |
| `mai_window_bridge` | 7 | 7 | 0 | 0 |
| `mark_apk_inspector` | 9 | 9 | 0 | 0 |
| **Total** | **149** | **149** | **0** | **0** |

All counts match the 9B reliability report’s per-crate numbers. The report’s
**total** does not.

### 1.2 The 140 arithmetic contradiction

The 9B report lists eight non-zero crates:

```
9 + 21 + 11 + 63 + 7 + 13 + 15 + 10 = 149
```

Yet it labels the total **140**. The eight counts are individually correct;
the total is arithmetically wrong. The fresh run confirms **149**, not 140.

The M4.18.9A baseline contains an even more explicit inconsistency:
“140 tests discovered, 140 executed, 143 passed” — an impossible result. The
9B milestone repeated the 140 expectation instead of recounting.

This is a reporting-integrity defect, not a test failure. The suite is
healthier than claimed; the report undercounts by 9.

---

## 2. Formatting Check

**Command:**
```bash
cargo fmt --all -- --check
```

**Result:** **exit 1**, **41 diffs**, all in:

```
android/mai-core/src/app_registry.rs
```

Example diffs:

```diff
-use crate::{AppId, AppMetadata, AppConfig, AppRuntimeInfo, AppState};
+use crate::{AppConfig, AppId, AppMetadata, AppRuntimeInfo, AppState};

-            .ok_or_else(|| RegistryError::InvalidPath("Could not determine data directory".to_string()))?
+            .ok_or_else(|| {
+                RegistryError::InvalidPath("Could not determine data directory".to_string())
+            })?
```

`app_registry.rs` is **untracked** (`??`) and its mtime is **2026-12-06
22:06:02 +07**, i.e. it predates the reliability report (mtime 2026-12-07
16:43:43 +07). The “Format PASS” claim was therefore false when written, not
an artifact of later edits.

`android/mai-core/src/lib.rs` is modified (`M`) but produced **no** fmt diff in
this run. An earlier audit note mentioned a `lib.rs` diff; the reproducible
fresh run shows only `app_registry.rs`. The evidence here is the fresh run.

**9B claim:** `cargo fmt --all -- --check` → ✅ PASS.
**Actual:** exit 1, 41 diffs. **FAILED.**

---

## 3. Build, Check, and Clippy

| Check | Fresh status | Notes |
|-------|--------------|-------|
| `cargo test --lib --workspace --offline` | **PASS** (exit 0) | Compiles all workspace test targets |
| `cargo check --workspace` | **IMPLICITLY VERIFIED** | The test build compiled the crates; not run as a separate command |
| `cargo clippy --workspace` | **NOT RERUN / UNVERIFIED** | 9B claims PASS with minor warnings; not independently confirmed |
| `cargo fmt --all -- --check` | **FAILED** (exit 1, 41 diffs) | Contradicts 9B “Format PASS” |

The test build emitted many `unused import` warnings (for example `mpsc`,
`warn`, `SystemTime`, `Deserialize`, `Serialize`, `Uuid`, `AtomicU64`). These
are warnings, not errors. They are consistent with the report’s “minor
warnings” phrasing for clippy, but clippy itself was not rerun.

---

## 4. What the Tests Actually Cover

The 149 tests are unit/negative-path tests. They do **not** exercise a real
Android container, Binder, DRM, or APK. Representative test names from the
fresh output:

### 4.1 Android runtime (11 tests)

```
tests::android_runtime_constructs_without_container
tests::launch_app_without_container_is_resource_unavailable
tests::stop_app_without_container_is_resource_unavailable
tests::present_buffer_without_graphics_service_is_resource_unavailable
tests::attaching_graphics_service_enables_graphics
tests::parse_pid_from_am_output_works
tests::parse_pid_from_am_output_missing
```

These test construction and failure paths. `launch_app` and `stop_app` are
expected to fail when no container is configured; no test invokes a real
`lxc-attach`, `am start`, or `am force-stop`.

### 4.2 Package manager (10 tests)

```
apk_installer::tests::test_install_without_container_is_permission_denied
apk_installer::tests::test_remove_without_container_is_permission_denied
apk_installer::tests::test_list_without_container_is_permission_denied
apk_installer::tests::test_validate_apk_without_container_works
apk_installer::tests::test_validate_arm64_apk_needs_translation
apk_installer::tests::test_inspect_x86_64_apk_no_translation
```

The APK tests use synthetic ZIP/EOCD bytes (`build_apk_bytes`) and validate
metadata. No test runs `pm install` in a container or installs a real APK.

### 4.3 Graphics bridge (63 tests)

Representative names:

```
host_surface_provider_tests::mock_provider_creates_and_destroys_surfaces
host_surface_provider_tests::mock_provider_tracks_surface_damage
host_surface_provider_tests::mock_provider_rejects_when_disconnected
tests::surface_creation_without_connection_fails_explicitly
service::tests::service_rejects_presentation_without_wayland
wayland_connection::tests::wayland_connection_state_is_consistent
android_dmabuf::tests::descriptor_roundtrip_is_lossless
```

The suite covers DMA-BUF descriptor parsing, Wayland state structures, DRM
format validation, and mock surface providers. It does not create a real GBM
surface, import a real DMA-BUF from Android, or present to a running Wayland
compositor.

### 4.4 Window bridge (7 tests)

```
hyprland_ipc::tests::test_parse_hyprland_event_window_open
hyprland_ipc::tests::test_parse_hyprland_event_activewindow
hyprland_ipc::tests::test_parse_hyprland_event_fullscreen
hyprland_ipc::tests::test_parse_hyprland_event_workspace
```

These are parser tests only. No Hyprland instance is running, and no socket
connection is exercised.

### 4.5 Input and audio (13 + 15 tests)

Input tests cover Android keycode mapping, touch identity, pointer buttons,
scroll, and gesture pass-through. Audio tests cover format calculations,
PipeWire SPA pod encoding, stream lifecycle, pause/resume, and volume/mute
transitions. Neither suite connects to a real Android `InputDispatcher` or
`AudioFlinger`.

### 4.6 Zero-test crates

`mai_android_platform`, `mai_clipboard_bridge`, `mai_notification_bridge`, and
`mai_security_manager` have **0 tests**. They compile, but their behavior is
not tested. The 9B report labels these “✅ COMPILE,” which is accurate but not a
functional verification.

---

## 5. Integration Gap

The passing unit suite does not validate any of the following:

| Integration point | Tested? |
|-------------------|---------|
| `lxc-attach` to the real container | No |
| `am start` / `am force-stop` | No |
| `pm install` / `pm list packages` | No |
| Binder open/ioctl/transaction | No |
| Binderfs mount | No |
| DRM/GBM device open | No |
| Real DMA-BUF import | No |
| Wayland surface presentation | No |
| Hyprland IPC socket | No |
| Android `InputDispatcher` → uinput | No |
| Android `AudioFlinger` → PipeWire | No |
| APK installation and launch | No |

The tests establish that the host-side Rust code compiles and that its
parsers/validators/state machines behave as unit-tested. They do not establish
that the Android pipeline works.

---

## 6. Report Comparison

| Claim | 9B report | Fresh result | Verdict |
|-------|-----------|--------------|---------|
| Tests discovered | 140 | 149 | **FAILED** |
| Tests executed | 140 | 149 | **FAILED** |
| Tests passed | 140 | 149 | **FAILED** |
| Tests failed | 0 | 0 | **VERIFIED** |
| Tests ignored | 0 | 0 | **VERIFIED** |
| Per-crate counts | 12 rows | Match | **VERIFIED** |
| Total arithmetic | 140 | 149 | **FAILED** |
| Format | PASS | exit 1, 41 diffs | **FAILED** |
| Clippy | PASS (minor warnings) | Not rerun | **UNVERIFIED** |
| Build | PASS | Test build exit 0 | **IMPLICITLY VERIFIED** |
| Integration tests | Pending | Absent | **UNVERIFIED** |
| No regressions | Claimed | Unit-only evidence | **UNVERIFIED** |

---

## 7. Verdict

| Question | Verdict |
|----------|---------|
| Does the host-side test suite pass? | **YES — 149/149, exit 0** |
| Are the per-crate counts accurate? | **YES** |
| Is the total 140? | **NO — 149** |
| Is formatting clean? | **NO — 41 diffs** |
| Is clippy independently verified? | **NO** |
| Do the tests prove Android integration? | **NO** |
| Is the reported “140/140, Format PASS” accurate? | **NO — FAILED** |

**Overall:** the suite is **VERIFIED PASS at 149 tests**, but the milestone’s
verification claims are **FAILED**. The tests are a useful host-side unit
baseline, not evidence of Android runtime readiness.

---

## 8. Recommendations

1. Replace the hardcoded 140 with a dynamically derived count; update the
   report to 149.
2. Run `cargo fmt --all` and commit the formatting; re-run `--check` to confirm
   exit 0.
3. Run `cargo clippy --workspace --all-targets` and record the exact warnings;
   do not conflate “minor warnings” with PASS.
4. Add integration tests gated behind a feature/flag, for example:
   - `lxc-attach` smoke test,
   - binderfs mount/open test in a disposable VM,
   - a synthetic APK install/launch test once Android userspace exists.
5. Keep unit tests separate from integration tests in the report; label the
   current suite “host-side unit tests” rather than “MAI complete.”
6. Fix the `app_registry.rs` formatting and add it to Git so the working tree
   is reviewable.

---

*End of MAI test reproduction results.*
