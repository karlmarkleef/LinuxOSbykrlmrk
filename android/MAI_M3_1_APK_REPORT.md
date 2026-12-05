# MAI M3.1 — APK Management Report

## Executive Summary

This report documents the APK management implementation for Milestone 3.1,
building on the existing `mark-apk-inspector` crate and extending
`mai-package-manager` with real APK installation and removal.

**Status: IMPLEMENTED — COMPILATION VALIDATED — UNIT TESTS PASSING — PHYSICAL VALIDATION PENDING**

## 1. Architecture

The APK management flow:

```
APK file on host
        |
        v
APK validation (mark-apk-inspector library)
        |
        v
Copy to container (/tmp via lxc-attach + base64)
        |
        v
pm install -r /tmp/<apk> (via lxc-attach)
        |
        v
pm list packages (verify installation)
        |
        v
PackageInfo returned to caller
```

Removal flow:

```
Package ID
        |
        v
pm uninstall <package_id> (via lxc-attach)
        |
        v
Verify removal
```

## 2. Files Modified

### `android/apk-installer/src/lib.rs` (NEW)
Library entry point that re-exports the `apk` module, allowing `mai-package-manager`
to use `inspect_apk()` directly without shelling out to the `mark-apk-inspect`
CLI binary.

### `android/apk-installer/Cargo.toml` (MODIFIED)
Added `[lib]` section targeting `src/lib.rs`.

### `android/apk-installer/src/main.rs` (MODIFIED)
Replaced `mod apk;` with `use mark_apk_inspector::apk;` to use the library
module instead of a private copy.

### `android/mai-package-manager/src/apk_installer.rs` (REWRITTEN)
Real APK installation/removal:
- `install_apk()` — validates APK via `inspect_apk()`, copies to container via
  base64-encoded `lxc-attach` shell, runs `pm install -r`, queries installed
  package name via `pm list packages`
- `remove_package()` — runs `pm uninstall <package_id>` via `lxc-attach`
- `list_installed_packages()` — runs `pm list packages` via `lxc-attach`
- `update_package()` — delegates to `install_apk()` (`pm install -r`)
- Container name required via `with_container_name()`; operations return
  `PermissionDenied` when no container is configured

### `android/mai-package-manager/Cargo.toml` (MODIFIED)
Added `mark-apk-inspector = { path = "../apk-installer" }` dependency.

## 3. Design Decisions

### 3.1 No external CLI dependency
The original `apk_installer.rs` invoked `mark-apk-inspect` as an external
process and parsed its JSON output. The new implementation uses
`mark_apk_inspector::apk::inspect_apk()` directly as a library function,
eliminating the CLI dependency and fragile JSON parsing.

### 3.2 Real package manager commands
Installation uses `pm install -r <apk>` inside the container via `lxc-attach`.
Removal uses `pm uninstall <package_id>`. No simulated installations, no
`tokio::time::sleep` placeholders.

### 3.3 File transfer
Files are copied into the container by base64-encoding the contents and
decoding inside the container via `echo '<encoded>' | base64 -d > <path>`.
This avoids depending on `lxc-file push` which may not be available.

### 3.4 Error handling
All failures surface as explicit `PackageManagerError` variants:
- `PermissionDenied` — no container configured
- `InvalidPackage` — APK validation failed
- `IoError` — file read/write failure
- `InstallationFailed` — `pm install` failed
- `RemovalFailed` — `pm uninstall` failed

## 4. Tests

| Test | Covers | Result |
|------|--------|--------|
| `test_inspect_arm64_apk_needs_translation` | APK ABI detection | PASS |
| `test_inspect_x86_64_apk_no_translation` | x86_64 APK no translation | PASS |
| `test_inspect_invalid_apk` | Invalid APK rejection | PASS |
| `test_install_without_container_is_permission_denied` | Container required | PASS |
| `test_remove_without_container_is_permission_denied` | Container required | PASS |
| `test_list_without_container_is_permission_denied` | Container required | PASS |
| `test_has_container_defaults_to_false` | Container state tracking | PASS |

## 5. WSL2 Limitations

- Real `pm install`/`pm uninstall` requires an LXC/Waydroid container with
  Android's package manager — not available in WSL2.
- Container-gated methods return `PermissionDenied` when no container is
  configured, which is the correct behavior (not a fake success).
- `cargo check` / `cargo test` / `cargo clippy` / `cargo fmt` work without
  the container.

## 6. Known Limitations

- Package name extraction from `AndroidManifest.xml` binary XML is not
  implemented; falls back to a generated UUID-based name.
- `pm install` output parsing for package name is best-effort.
- Signature verification is not implemented (`verify_signatures` field exists
  but is not enforced).

## 7. Integration with `mai-android-runtime`

The `AndroidRuntime` can use `ApkInstaller` to install APKs before launching
apps. The container name from `AndroidContainerManager` is passed to
`ApkInstaller::with_container_name()`.

---

*Report generated: 2026-11-18*  
*MAI M3.1 APK Management Report*
