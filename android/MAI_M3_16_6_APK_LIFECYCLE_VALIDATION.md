# MAI M3.16.6 — APK Installation and Application Lifecycle

**Status:** SOURCE EXISTS — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**Dependency:** Android container not running (see M3.16.3)

---

## 1. MAI Package Manager — Source Code Status

The `mai-package-manager` crate contains the `ApkInstaller` implementation:

| Capability | Method | Status |
|------------|--------|--------|
| APK metadata inspection | `inspect_apk()` | SOURCE EXISTS |
| Package installation | `install_apk()` | SOURCE EXISTS |
| Package removal | `remove_package()` | SOURCE EXISTS |
| Package listing | `list_installed_packages()` | SOURCE EXISTS |
| Package update | `update_package()` | SOURCE EXISTS |
| Container check | `has_container()` | SOURCE EXISTS |

---

## 2. APK Installation Pipeline

The `install_apk()` method performs:

1. **Container availability check** — Returns `PermissionDenied` if no container configured
2. **APK validation** — Reads and validates APK file
3. **Copy to container** — Copies APK to container's `/tmp` directory
4. **Package installation** — Runs `pm install` via `lxc-attach`
5. **Package info extraction** — Returns `PackageInfo` with metadata

---

## 3. APK Metadata Support

| Field | Source | Status |
|-------|--------|--------|
| Package name | APK manifest | IMPLEMENTED |
| Version code | APK manifest | IMPLEMENTED |
| Version name | APK manifest | IMPLEMENTED |
| Entry point (activity) | APK manifest | IMPLEMENTED |
| Signing | APK signature | NOT IMPLEMENTED |
| Split APKs | Multiple APK files | NOT IMPLEMENTED |

---

## 4. Application Lifecycle Manager — Source Code Status

The `mai-android-runtime` crate implements application lifecycle:

| Capability | Method | Status |
|------------|--------|--------|
| App discovery | `apps` map lookup | SOURCE EXISTS |
| App launch | `launch_app()` via `am start` | SOURCE EXISTS |
| Process monitoring | `app_pid()` tracking | SOURCE EXISTS |
| App pause | `pause_app()` | SOURCE EXISTS |
| App resume | `resume_app()` | SOURCE EXISTS |
| App termination | `stop_app()` via `am force-stop` | SOURCE EXISTS |
| Crash detection | `AppProcessState::Crashed` | NOT IMPLEMENTED |

---

## 5. Acceptance Criteria (Not Yet Met)

- [ ] APK metadata inspection works
- [ ] APK installation via `pm install` succeeds
- [ ] Package registration verified
- [ ] Application launch via `am start` succeeds
- [ ] Android process creation verified
- [ ] Application termination via `am force-stop` succeeds
- [ ] Split APK support investigated
- [ ] APK signing verification investigated

---

## 6. Critical Requirements

- **Never treat APK extraction as installation** — Must use Android's Package Manager
- **Never execute APK as Linux binary** — Must run through Android runtime
- **Never report fake launch success** — Must verify via `am start` success + PID tracking

---

## 7. Files Created

- `android/MAI_M3_16_6_APK_LIFECYCLE_VALIDATION.md` — this document

No source code changes.