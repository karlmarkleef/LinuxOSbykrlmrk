# MAI M3.14 Phase E — APK Installation Design

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs how Android APK applications will be installed, managed, and launched within the MAI Android runtime environment. No installation code is implemented; this is a design document only.

## 2. APK Format Overview

An Android Package (APK) is a ZIP archive containing:
- `AndroidManifest.xml` — App manifest (package name, permissions, activities, services)
- `classes.dex` — Compiled Dalvik bytecode
- `resources.arsc` — Compiled resources
- `res/` — Raw resources
- `assets/` — Raw assets
- `lib/` — Native libraries (per ABI: armeabi-v7a, arm64-v8a, x86, x86_64)
- `META-INF/` — Signature and signature verification files

## 2. APK Installation Pipeline

### 2.1 Installation Steps

```
APK File
    ↓
Verify Signature (optional but recommended)
    ↓
Parse AndroidManifest.xml (package name, version, permissions)
    ↓
Extract native libraries (per ABI)
    ↓
Create app data directory (/data/data/<package_name>/)
    ↓
Register with Package Manager
    ↓
Create app data directories
    ↓
App ready to launch
```

### 2.2 Required Android Runtime Components

For APK installation, the Android runtime must provide:

| Component | Purpose | Required for MAI? |
|-----------|---------|-------------------|
| Package Manager | Install, query, remove apps | YES |
| Package Installer | Verify, extract, register APKs | YES |
| Package Manager Service | System service for package ops | YES (in container) |
| ART Runtime | Execute DEX bytecode | YES |
| Zygote | Pre-fork app processes | YES |
| Package Manager Service | System service for app ops | YES |

### 2.3 MAI APK Installation Flow

```
User Double-Clicks APK
    ↓
MAI Package Manager validates APK
    ↓
Verify APK signature (optional but recommended)
    ↓
Parse AndroidManifest.xml (package name, version, permissions)
    ↓
Extract native libraries (per ABI: arm64-v8a, x86_64)
    ↓
Create app data directory (/data/data/<package_name>/)
    ↓
Register with Android Package Manager
    ↓
Create app data directories
    ↓
App appears in app launcher
    ↓
User taps app icon → am start → ActivityManagerService
    ↓
Zygote forks new app process
    ↓
App's main activity starts
    ↓
App creates Surface/Window
    ↓
App renders to AImageReader (if cooperating with MAI agent)
    ↓
MAI Agent acquires buffer via AImageReader
    ↓
DMA-BUF fd sent via SCM_RIGHTS to MAI host
```

## 3. APK Installation Architecture

### 3.1 Components

| Component | Responsibility | Location |
|-----------|---------------|----------|
| APK Installer | Parse, verify, install APKs | Host (MAI) |
| Package Manager Service | Register, query, remove apps | Android container |
| Package Manager (client) | Client-side package queries | Android container |
| App Launcher | Launch apps from desktop | MAI host or Android container |

### 3.2 MAI Package Manager Responsibilities

The MAI package manager (`apk-installer` crate) is responsible for:

1. **APK Validation:** Verify APK structure (ZIP, AndroidManifest.xml, resources)
2. **APK Installation:** Extract native libraries, register with container package manager
3. **App Launch:** Launch installed apps via container
4. **App Removal:** Remove installed apps
5. **App Listing:** List installed apps

### 4. APK Installation Flow Details

#### 4.1 APK Validation

```
APK File
    ↓
Verify ZIP structure
    ↓
Locate AndroidManifest.xml
    ↓
Parse package name, version, permissions
    ↓
Extract native libraries per ABI (arm64-v8a, x86_64)
    ↓
Verify signature (optional but recommended)
```

#### 4.2 Installation Steps

1. Validate APK structure
2. Extract native libraries per ABI
3. Create app data directory
4. Register with container package manager
5. Update app launcher

## 5. Android Application Launch

### 5.1 Launch Flow

```
User Double-Clicks App Icon (MAI Desktop)
    ↓
MAI sends launch command to container
    ↓
Container launches app via lxc-attach or adb shell
    ↓
Zygote forks new app process
    ↓
App's main activity starts
    ↓
App creates Surface/Window
    ↓
App renders to AImageReader (if cooperating with MAI agent)
    ↓
MAI Agent acquires buffer via AImageReader
    ↓
DMA-BUF fd transferred via SCM_RIGHTS to MAI host
```

### 5.2 Launch Methods

| Method | Pros | Cons |
|--------|------|------|
| `am start` via adb | Simple, well-documented | Requires adb, container must be running |
| `lxc-attach am start` | Direct container access | Requires LXC container |
| `am start` via agent | Agent-controlled | Requires agent running in container |
| Direct AImageReader | Direct buffer sharing | Requires app cooperation |

## 5. Application Identity

Each Android application has:
- **Package Name:** Unique identifier (e.g., `com.example.myapp`)
- **Version Code:** Numeric version
- **Version Name:** Human-readable version
- **Package Signature:** Cryptographic signature

## 6. Files Created

- `android/MAI_M3_14_PHASE_E_APK_MANAGEMENT.md` — this document

No source code changes in this phase.

## 7. Next Steps

Proceed to Phase M3.14-F — Native Window Integration Design, to design how Android application surfaces map to Linux compositor windows.
