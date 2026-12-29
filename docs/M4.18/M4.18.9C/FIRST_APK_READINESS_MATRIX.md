# M4.18.9C — First APK Readiness Matrix

**Project:** Mark Linux / LEOS
**Question:** can MAI install and launch a real Android APK today?
**Audit date:** 2026-12-07
**Mode:** read-only. No APK was installed, launched, or executed. No container
command was run.
**Answer:** **No.** The host-side code paths exist and are unit-tested, but
none of the eight runtime capabilities has been exercised against a real
Android userspace.

---

## 1. The Eight Capabilities

The 9B APK report defines the pipeline as eight components. This audit assesses
each at three levels:

- **Code:** is there a real implementation (not a stub)?
- **Unit tests:** do the tests exercise meaningful host-side logic?
- **Runtime:** has it been executed against Android/Binder/DRM/Wayland?

| # | Capability | Component | Code | Unit tests | Runtime | Verdict |
|---|------------|-----------|------|------------|---------|---------|
| 1 | APK metadata inspection | `mark-apk-inspector` | Real ZIP/APK parser | 9 tests; synthetic APK bytes | No real APK inspected | **PARTIALLY VERIFIED** |
| 2 | APK validation | `mai-package-manager` validation path | Real validation using inspector | 3 validation tests; synthetic APK | No real APK validated against Android | **PARTIALLY VERIFIED** |
| 3 | APK installation | `ApkInstaller` (`pm install`) | Real `lxc-attach` + `pm install -r` | 10 tests; all “without container” or synthetic | No `pm`, no install | **BLOCKED** |
| 4 | App launch | `mai-android-runtime` (`am start`) | Real `lxc-attach` + `am start -n` | 11 tests; all negative/parse | No `am`, no launch | **BLOCKED** |
| 5 | Graphics / DMA-BUF / Wayland | `mai-graphics-bridge` | Real GBM/Wayland/DMA-BUF code paths | 63 tests; mock provider, parser/state | No `/dev/dri`, no Wayland | **BLOCKED** |
| 6 | Window integration | `mai-window-bridge` | Real Hyprland IPC code | 7 parser tests | No Hyprland socket | **BLOCKED** |
| 7 | Input integration | `mai-input-bridge` | Real Android→Linux key/touch mapping | 13 mapping/state tests | No Android InputDispatcher, no uinput runtime | **BLOCKED** |
| 8 | Audio integration | `mai-audio-bridge` | Real PipeWire/SPA code | 15 format/lifecycle tests | No Android AudioFlinger, no PipeWire stream | **BLOCKED** |

**Runtime-verified: 0 of 8.** **Code present: 8 of 8.** **Partially verified
at unit level: 2 of 8.** **Blocked: 6 of 8.**

---

## 2. Capability Detail

### 2.1 APK metadata inspection — PARTIALLY VERIFIED

- `mark-apk-inspector` has 9 tests.
- `ApkInstaller::install_apk` calls
  `mark_apk_inspector::apk::inspect_apk(&apk_data)` before installation.
- Tests build synthetic ZIP/EOCD bytes (`build_apk_bytes`) and validate
  central-directory parsing, ABI detection, and package-name extraction.
- No real APK file was inspected in the audited test run.

**Gap:** parser correctness on real-world APKs (v2/v3 signatures, split APKs,
compressed resources, large manifests) is unverified.

### 2.2 APK validation — PARTIALLY VERIFIED

- Tests: `test_validate_invalid_apk`,
  `test_validate_apk_without_container_works`,
  `test_validate_arm64_apk_needs_translation`.
- Validation checks metadata and ABI translation needs; it does not verify
  Android package signatures or `pm` compatibility.
- No real APK was validated.

**Gap:** signature verification, split APK handling, and actual `pm install`
acceptance.

### 2.3 APK installation — BLOCKED

The code path is real:

```rust
// apk_installer.rs
let install_output = self
    .run_in_container(
        container_name,
        &["pm", "install", "-r", &container_tmp_path],
    )
    .await?;
```

`copy_to_container` uses `lxc-attach` with a stdin pipe to write the APK into
the container’s `/tmp`. This is a genuine implementation, not a stub.

But:

- The container has no `pm` binary (no Android userspace).
- No Android `installd`, `package` service, or `system_server`.
- No binder devices for the package manager.
- All 10 package-manager tests either use synthetic APKs or expect a
  “without container” error:
  `test_install_without_container_is_permission_denied`,
  `test_remove_without_container_is_permission_denied`,
  `test_list_without_container_is_permission_denied`.

**Verdict:** code present; runtime **BLOCKED**.

### 2.4 App launch — BLOCKED

The code path is real:

```rust
// mai-android-runtime/src/lib.rs
let output = Command::new("lxc-attach")
    .args([
        "-n", container_name,
        "--",
        "am", "start", "-n",
        &format!("{package}/{activity}"),
    ])
    .output()
    .await?;
```

Tests are negative/parse-only:

- `launch_app_without_container_is_resource_unavailable`
- `stop_app_without_container_is_resource_unavailable`
- `parse_pid_from_am_output_works`
- `parse_pid_from_am_output_missing`

There is no `am` binary, no `ActivityManager`, no `zygote`, and no app process.

**Verdict:** code present; runtime **BLOCKED**.

### 2.5 Graphics / DMA-BUF / Wayland — BLOCKED

The graphics bridge contains real code for:

- DRM device discovery (`/dev/dri/renderD128`, `/dev/dri/card0`),
- GBM buffer creation/import,
- DMA-BUF metadata parsing and `SCM_RIGHTS` descriptor passing,
- Wayland `zwp_linux_dmabuf_v1` surface submission.

The 63 tests are strong unit tests, but they are not a runtime:

- `host_surface_provider_tests::mock_provider_*` uses a mock provider.
- `tests::surface_creation_without_connection_fails_explicitly` expects the
  no-Wayland failure path.
- `service::tests::service_rejects_presentation_without_wayland` expects
  rejection.
- The container has **no `/dev/dri`**, no `/run/user/0`, no Wayland socket, and
  no running Weston. The host DRM device is `faux_driver`.
- No Android `SurfaceFlinger`/`Gralloc` output exists to import.

**Verdict:** code present; runtime **BLOCKED**.

### 2.6 Window integration — BLOCKED

`mai-window-bridge` has a real Hyprland IPC client:

- socket discovery via `HYPRLAND_INSTANCE_SIGNATURE`,
- `UnixStream` command/reply protocol,
- event subscription parser.

The 7 tests only parse event lines:

```
test_parse_hyprland_event_window_open
test_parse_hyprland_event_activewindow
test_parse_hyprland_event_fullscreen
test_parse_hyprland_event_workspace
```

No Hyprland process is running in the WSL build host, no socket connection is
made, and no Android window exists to map.

**Verdict:** code present; runtime **BLOCKED**.

### 2.7 Input integration — BLOCKED

`mai-input-bridge` implements Android keycode→Linux key mapping, touch
identity, pointer buttons, scroll, and gesture pass-through. The 13 tests cover
mapping and state transitions.

Runtime prerequisites absent:

- Android `InputDispatcher`/`InputFlinger`,
- a real `/dev/uinput` device in the container,
- a focused Android window,
- an input event source.

**Verdict:** code present; runtime **BLOCKED**.

### 2.8 Audio integration — BLOCKED

`mai-audio-bridge` implements PipeWire/SPA format encoding, stream lifecycle,
pause/resume, and volume/mute. The 15 tests cover format calculations and SPA
pod encoding.

Runtime prerequisites absent:

- Android `AudioFlinger`/`AudioService`,
- a PipeWire daemon and session in the container,
- an audio route for the app,
- a real PCM stream.

**Verdict:** code present; runtime **BLOCKED**.

---

## 3. End-to-End Chain

The intended pipeline is:

```
APK file
  │
  ▼
mark-apk-inspector  ── metadata ──►  ApkInstaller
  │                                      │
  │                                      ▼
  │                              lxc-attach → pm install
  │                                      │
  │                                      ▼
  │                              Android package manager
  │                                      │
  │                                      ▼
  │                              AndroidRuntime
  │                                      │
  │                                      ▼
  │                              lxc-attach → am start
  │                                      │
  │                                      ▼
  │                              zygote / system_server / servicemanager
  │                                      │
  │                                      ▼
  │                              Binder IPC
  │                                      │
  │                                      ▼
  │                              SurfaceFlinger + Gralloc/GBM → DMA-BUF
  │                                      │
  │                                      ▼
  │                              MAI Graphics Bridge → Wayland → Hyprland
  │
  ├── AudioFlinger → MAI Audio Bridge → PipeWire
  └── InputDispatcher → MAI Input Bridge → uinput
```

### 3.1 Missing links

| Link | State |
|------|-------|
| Real APK file | No APK artifact or install test |
| Android `pm` / package manager | Absent |
| Android `am` / ActivityManager | Absent |
| Android `init` / `zygote` / `system_server` | Absent |
| Android `servicemanager` | Absent |
| Binder devices / binderfs | Not mounted |
| SurfaceFlinger / Gralloc | Absent |
| DRM/GBM device in container | Absent |
| Wayland compositor/socket | Absent |
| Hyprland window manager | Not running |
| AudioFlinger / PipeWire session | Absent |
| InputDispatcher / uinput | Absent |
| Per-app UID / SELinux isolation | Not implemented in the container |

Only the host-side Rust adapters and their unit tests exist. The Android half
of the chain is entirely absent.

---

## 4. Can MAI Launch a Real APK?

**No.**

Reasons, in order of immediacy:

1. **No Android userspace.** The container is Ubuntu 22.04.5 with libraries,
   not Android. There is no `init`, `servicemanager`, `zygote`,
   `system_server`, `installd`, `pm`, or `am`.
2. **No Binder runtime.** The kernel has Binder built in, but binderfs is not
   mounted and there are no binder devices.
3. **No graphics runtime.** No `/dev/dri`, no Wayland socket, no compositor;
   the host DRM device is `faux_driver`.
4. **No APK artifact or install test.** The pipeline has never received a real
   APK.
5. **The code paths are untested against a container.** They compile and have
   negative-path unit tests, but no `lxc-attach` command has been executed by
   them in the audited evidence.

The 9B APK report is honest that installation/execution is “PENDING.” The
problem is the milestone-level readiness claim and the “140/140” framing, not
the report’s pending status.

---

## 5. Minimum Proof of a First APK

A defensible first-APK milestone requires:

1. A bootable kernel with Binder + the LEOS rootfs (see
   `KERNEL_ARTIFACT_VERIFICATION.md`).
2. A minimal Android userspace containing at least:
   `init`, `servicemanager`, `zygote`, `system_server`, `installd`, `pm`, `am`,
   and a headless `SurfaceFlinger` or a graphics stub.
3. Binderfs mounted and exposed to the container.
4. A trivial APK (for example a “Hello World” activity) copied into the
   container.
5. Evidence:
   - `pm install -r /tmp/hello.apk` succeeds,
   - `pm list packages` shows the package,
   - `am start -n <package>/<activity>` succeeds,
   - `dumpsys activity` shows the activity,
   - a surface/screenshot or a logged frame is produced.
6. A security check: the container must not be a privileged, unconfined root
   sandbox if it runs untrusted APKs.

Until steps 1–5 produce captured output, “MAI can launch an APK” is unproven.

---

## 6. Security Caution

Do **not** install or run an untrusted APK in the current container:

- `UNPRIVILEGED false`,
- `lxc.apparmor.profile = unconfined`,
- no seccomp (`Seccomp: 0`),
- `NoNewPrivs: 0`,
- 36 capabilities,
- no effective cgroup memory/CPU/PID limits,
- no per-app UID or SELinux enforcement.

A malicious APK would have a very large attack surface against the host
kernel. The first APK test should use a known-good, self-built APK in a
disposable VM.

---

## 7. Verdict

| Question | Verdict |
|----------|---------|
| Is the APK inspection code real? | **YES — PARTIALLY VERIFIED** |
| Is the APK validation code real? | **YES — PARTIALLY VERIFIED** |
| Is the install code real? | **YES — BLOCKED at runtime** |
| Is the launch code real? | **YES — BLOCKED at runtime** |
| Is graphics code real? | **YES — BLOCKED at runtime** |
| Is window integration real? | **YES — BLOCKED at runtime** |
| Is input integration real? | **YES — BLOCKED at runtime** |
| Is audio integration real? | **YES — BLOCKED at runtime** |
| Has any real APK been installed? | **NO** |
| Has any real APK been launched? | **NO** |
| Can MAI launch a real APK today? | **NO — FAILED/BLOCKED** |

**Overall: 0/8 runtime capabilities verified; 8/8 code present; first APK
readiness FAILED.** The next milestone must build the Android userspace and
Binder/graphics runtime before the APK pipeline can be tested.

---

*End of first APK readiness matrix.*
