# MAI M3.15.6 — APK Package Management Implementation

**Status:** PLANNED — SOURCE EXISTS, NOT RUNTIME TESTED  
**Date:** 2026-11-20  
**Dependency:** Arch Linux installed inside marklinux-main VM, Android container (Waydroid)

---

## 1. Scope

Implement MAI Package Manager interfaces for APK management: metadata inspection, package identity, version info, entry-point discovery, install/uninstall/update, state tracking.

## 2. Existing Implementation

The `mai-package-manager` crate already exists with `ApkInstaller`:

| Feature | Status | Notes |
|---------|--------|-------|
| APK metadata inspection | IMPLEMENTED | Uses `mark-apk-inspector` library |
| Package identity | IMPLEMENTED | PackageInfo with id, name, version |
| Version information | IMPLEMENTED | Version code and name |
| Entry-point discovery | IMPLEMENTED | Activity extraction from APK |
| Package state tracking | IMPLEMENTED | has_container(), installed state |
| Install request | IMPLEMENTED (not runtime tested) | Copies APK to container, runs `pm install` |
| Uninstall request | IMPLEMENTED (not runtime tested) | Runs `pm uninstall` via lxc-attach |
| Update request | IMPLEMENTED | Delegates to install_apk (pm install -r) |
| Split APK support | NOT IMPLEMENTED | Single APK only |
| Signing verification | NOT IMPLEMENTED | No signature checking |
| Android permissions | NOT IMPLEMENTED | No permission grant |

## 3. Package Manager Design

```rust
pub struct ApkInstaller {
    container_name: Option<String>,
}

impl ApkInstaller {
    pub async fn install_apk(&self, apk_path: &Path) -> PackageManagerResult<PackageInfo>;
    pub async fn remove_package(&self, package_id: &str) -> PackageManagerResult<()>;
    pub async fn list_installed_packages(&self) -> PackageManagerResult<Vec<String>>;
    pub async fn update_package(&self, apk_path: &Path) -> PackageManagerResult<PackageInfo>;
    pub fn has_container(&self) -> bool;
}
```

## 4. Critical Requirement

**Never treat APK extraction as installation.** Actual installation must use Android's real Package Manager (`pm install`) inside the Android container.

**Never execute APK files as native Linux executables.**

## 5. Tests Required

| Test | Description |
|------|-------------|
| APK metadata inspection | Parse APK, extract package name, version |
| Package identity | Verify package ID matches APK manifest |
| Install without container | Return PermissionDenied |
| Install with container | Copy APK, run pm install, verify success |
| Uninstall | Run pm uninstall, verify package removed |
| List packages | Run pm list packages |
| Update package | Reinstall with pm install -r |

## 6. Files Created

- `android/MAI_M3_15_6_APK_MANAGER_IMPLEMENTATION.md` — this document

No source code changes in this phase.