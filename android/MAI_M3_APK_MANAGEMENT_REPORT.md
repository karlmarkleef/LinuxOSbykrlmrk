# MAI M3 — APK Management Report

## Executive Summary

This report documents the APK management component of Milestone 3 (Android
Runtime & Desktop Integration). It builds on the existing `mark-apk-inspect`
tool (`android/apk-installer/`) which provides pure-Rust APK inspection, and
adds real APK installation/removal (`mark-apk-install`).

**Status: PARTIALLY IMPLEMENTED — INSPECTION EXISTS, INSTALL/REMOVE PLANNED**

The existing `apk-installer` crate already provides:
- `mark-apk-inspect` — validates APKs, detects native ABIs, determines ARM
  translation need.
- `apk.rs` — pure-Rust ZIP central directory reader (no external crates).

Missing for full APK management:
- APK *installation* (copy to app store, register in `MaiRuntime`).
- APK *removal* (unregister, delete from app store).
- Package metadata extraction from `AndroidManifest.xml` (package name, activity).

## 1. Existing Component: `mark-apk-inspect`

**Location:** `android/apk-installer/src/main.rs`, `src/apk.rs`

The inspector reads the ZIP central directory and reports:
- `valid_apk` — whether the APK parses.
- `supported_abis` — list of native ABIs (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`).
- `has_native_x86_64` / `has_native_arm64`.
- `needs_arm_translation` — true if only ARM native libs present.
- `translation_method` — `"libndk-translation"` or `"none"`.
- `files_count` — number of entries.

Unit tests (4) cover: arm64-only needs translation, x86_64+arm64 no translation,
pure-Java no ABI, invalid APK rejected, ABI detection.

## 2. Planned Component: `mark-apk-install`

**Location:** `android/apk-installer/src/` (refactor `apk.rs` → `lib.rs` + add `install.rs`)

### 2.1 Design

Refactor `apk.rs` into a library (`src/lib.rs`) exposing `inspect_apk`, then add:

- `src/install.rs` — `install_apk(path, app_store)` and `remove_apk(package, app_store)`.
- `src/main.rs` — support `inspect` and `install` subcommands.

Install flow:
1. Validate APK via `inspect_apk`.
2. Extract package name / main activity from `AndroidManifest.xml` (requires XML
   parsing — `roxmltree` is already a `mai-core` dep; add to `apk-installer` or
   use a minimal parser).
3. Copy APK to app store (`/var/lib/mai/apps/<package>/`).
4. Register app in `MaiRuntime` via `register_app(AppConfig)` with `AppMetadata`
   from the manifest.
5. Record ABI/translation info in metadata.

### 2.2 Dependencies

No new crates strictly required if `AndroidManifest.xml` parsing uses a minimal
string-based approach. `roxmltree` (already in workspace via `mai-core`) could be
added to `apk-installer` for robust manifest parsing — justified because manifest
parsing is core to APK installation.

## 3. Integration with `mai-core`

Installing an APK registers the app in `MaiRuntime`:

```rust
runtime.register_app(AppConfig {
    app_id: AppId::new(package, activity),
    metadata: AppMetadata { package_name, activity_name, label, ... },
    ..Default::default()
});
```

This puts the app in `Stopped` state. Launching (`StartApp`) then drives the
`AndroidRuntime` driver (M3 core) to start the actual process.

## 4. WSL2 Limitations

- No Android container → installation can register metadata but cannot actually
  install into a running Android system.
- Tests using synthetic APKs (from `apk.rs` test helpers) work without hardware.
- Real install/remove integration tests skip without a container.

## 5. Test Plan

| Test | Type | Hardware-gated? |
|------|------|-----------------|
| inspect valid synthetic APK | unit | No |
| inspect invalid APK | unit | No |
| install copies APK to app store | unit (tempdir) | No |
| install registers app in runtime | unit | No |
| remove deletes app + unregisters | unit (tempdir) | No |
| install invalid APK errors | unit | No |

## 6. Files

| File | Status |
|------|--------|
| `android/apk-installer/src/apk.rs` | Existing library (inspection) |
| `android/apk-installer/src/main.rs` | Existing binary (inspect) |
| `android/apk-installer/src/lib.rs` | **Planned** (refactor apk.rs → lib) |
| `android/apk-installer/src/install.rs` | **Planned** (install/remove logic) |
| `android/apk-installer/Cargo.toml` | **Planned** (add lib target + roxmltree dep) |

---

*Report generated: 2026-11-18*  
*MAI M3 APK Management Report*
