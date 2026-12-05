# MAI M3.18.9 — APK Installation and Application Lifecycle

**Status:** SOURCE EXISTS — NOT RUNTIME TESTED  
**Date:** 2026-11-21  
**Dependency:** Android container not running (see M3.18.6)

---

## 1. MAI Package Manager — Source Code Status

| Capability | Method | Status |
|------------|--------|--------|
| APK metadata inspection | `inspect_apk()` | SOURCE EXISTS |
| Package installation | `install_apk()` | SOURCE EXISTS |
| Package removal | `remove_package()` | SOURCE EXISTS |
| Package listing | `list_installed_packages()` | SOURCE EXISTS |
| Package update | `update_package()` | SOURCE EXISTS |

---

## 2. APK Installation Pipeline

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

## 4. Tests Required

| Test | Description |
|------|-------------|
| APK metadata inspection | Parse APK, extract package name, version |
| Package identity | Verify package ID matches APK manifest |
| Install without container | Return PermissionDenied |
| Install with container | Copy APK, run pm install, verify success |
| Uninstall | Run pm uninstall, verify package removed |
| List packages | Run pm list packages |
| Update package | Reinstall with pm install -r |

---

## 5. Critical Requirements

- **Never treat APK extraction as installation** — Must use Android's Package Manager
- **Never execute APK as Linux binary** — Must run through Android runtime
- **Never report fake launch success** — Must verify via `am start` success + PID tracking

---

## 6. Files Created

- `android/MAI_M3_18_9_APK_LIFECYCLE.md` — this document

No source code changes.