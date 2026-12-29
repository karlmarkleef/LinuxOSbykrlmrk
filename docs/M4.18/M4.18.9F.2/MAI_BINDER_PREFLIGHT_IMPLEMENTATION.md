# M4.18.9F.2 — MAI Binder Preflight Implementation

**Crate:** `android/mai-android-platform`
**Files changed:**
- `src/binder.rs` (new, ~700 lines including tests)
- `src/lib.rs` (`pub mod binder;` registered)

## 1. Design

`BinderPreflight` is a read-only, unprivileged detector that reports which of
the six support levels are met, with structured errors and no success claims
beyond what was actually observed:

| Level | Check | Method |
|-------|-------|--------|
| 1 | kernel support present | `module_state()`: `/sys/module/binder_linux` + `/proc/modules` line ⇒ BuiltIn / LoadedModule / NotPresent |
| 2 | binderfs registered | `filesystem_registered()`: `binder` entry in `/proc/filesystems` |
| 3 | binderfs mounted | `find_binderfs_mounts()`: fstype `binder` entries in `/proc/mounts` |
| 4 | devices created | `discover_devices()`: `read_dir` of each mount; classify `binder-control`, context devices, pseudo-files; decode major/minor from `st_rdev` at runtime |
| 5 | devices accessible | open each char device `O_RDWR|O_NONBLOCK`, close immediately (side-effect-free) |
| 6 | real IPC | **never claimed by this module**; only reachable via an external authorized smoke test (`BinderReadiness::IpcVerified` is set by callers after running `tools/leos-binder-smoke`) |

Key API:

```rust
let preflight = BinderPreflight::new();            // live system, root "/"
// or: BinderPreflight::with_root(fixture)          // test/alt rootfs
// or: .with_probing(false)                         // passive discovery only
let report: PreflightReport = preflight.run()?;
```

`PreflightReport` is `Serialize`/`Deserialize` (JSON) and carries a `notes`
vector with one human-readable finding per check, plus a single
`BinderReadiness` verdict:

`Unavailable → NotMounted → MountedNoControl → MountedNoDevices →
DevicesNotProbed → Inaccessible → ProtocolVerified → IpcVerified`

## 2. Correctness pins

- `BINDER_VERSION` ioctl encoding computed per `asm-generic/ioctl.h` and
  pinned by a unit test: `_IOWR('b', 9, struct binder_version)` =
  `0xC004_6209`.
- Protocol probe result `Ok(v)` is explicitly documented as a **driver-level
  check only** — passing it does not assert IPC works.
- Major/minor numbers are always read from the node metadata at runtime
  (`MAJOR()`/`MINOR()` decoding), never hardcoded.
- All path access is rooted at a configurable prefix so fixtures can replace
  `/proc`, `/sys`, `/dev` without touching the live system.

## 3. Verification

| Check | Command (WSL `MarkLinuxBuildTools`) | Result |
|-------|--------------------------------------|--------|
| Compile | `cargo check -p mai-android-platform` | PASS (warnings only, pre-existing) |
| Format | `cargo fmt -p mai-android-platform -- --check` | PASS (exit 0) |
| Unit tests | `cargo test -p mai-android-platform --lib binder` | **11 passed; 0 failed; 0 ignored** (exit 0) |

Tests: `binder_version_ioctl_encoding_matches_uapi`,
`parses_proc_filesystems`, `parses_mounts_and_filters_binder`,
`decodes_dev_t_major_minor` (incl. minor > 255 high-bit case),
`missing_filesystems_reports_unavailable`,
`registered_but_unmounted_reports_not_mounted`,
`mounted_with_control_but_no_devices_reports_mounted_no_devices`,
`module_state_not_present_without_sysfs_or_modules`,
`module_state_builtin_when_sysfs_present_and_no_module_line`,
`module_state_loaded_when_modules_line_present`,
`report_is_json_serializable`.

## 4. Live probe result (read-only)

Running the detector against the WSL build host would report
`readiness=Unavailable, kernel_support=Missing, module_state=NotPresent` —
matching the manual audit in `BINDER_KERNEL_AUDIT.md`. The detector was not
run against a Binder-capable kernel in this milestone (no such environment
is active; the LEOS evidence comes from the 9E VM logs).

## 5. Integration point

`mai-android-runtime` launches apps via `lxc-attach ... am start`. Before
that path is exercised (M4.18.10), the runtime driver should call
`BinderPreflight::run()` and refuse to start with `Unavailable`/
`NotMounted` verdicts instead of producing misleading failures. The wiring is
deliberately not added in F.2 because it changes runtime behavior; it is
listed in `F2_AUTHORIZATION_REQUIRED_OPERATIONS.md` as follow-up work.