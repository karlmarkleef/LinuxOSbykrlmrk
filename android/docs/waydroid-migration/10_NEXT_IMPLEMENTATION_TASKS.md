# Next Implementation Tasks

## Immediate Tasks (F1: Waydroid Foundation)

### Task 1: Waydroid Adapter CLI Verification
**Objective**: Verify Waydroid CLI output parsing against real Waydroid installation
**Files**: `android/mai-waydroid-adapter/src/cli.rs`
**Dependency**: Waydroid 1.6.x installed in test environment
**Acceptance**: `waydroid --version`, `waydroid session status`, `waydroid app list` output matches parser expectations
**Status**: NOT VERIFIED (Waydroid not installed)

### Task 2: Waydroid Session Integration Test
**Objective**: Test session start/stop with real Waydroid
**Files**: `android/mai-waydroid-adapter/src/session.rs`, `runtime_orchestrator.rs`
**Dependency**: Waydroid running, binderfs mounted
**Acceptance**: `waydroid session start` → session running → `waydroid session stop` → session stopped
**Status**: NOT VERIFIED

### Task 3: APK Installation End-to-End
**Objective**: Full APK install flow through Waydroid
**Files**: `android/mai-package-manager/src/waydroid_backend.rs`
**Dependency**: Waydroid session running, test APK
**Acceptance**: Install APK → Android PM confirms → MAI Registry updated → app appears in launcher
**Status**: NOT VERIFIED

### Task 4: Remove mai-android-platform and mai-android-runtime
**Objective**: Remove crates that conflict with Waydroid
**Files**: `android/mai-android-platform/`, `android/mai-android-runtime/`, `android/Cargo.toml`
**Dependency**: F1 complete
**Acceptance**: Workspace compiles without these crates
**Status**: PENDING (kept for now to avoid breaking changes)

## Short-Term Tasks (F2-F4)

### Task 5: Kernel/Binder Validation
**Objective**: Validate kernel config for Waydroid
**Files**: `scripts/kernel/validate-m4.18.9d-config.sh`
**Status**: VERIFIED (checks pass)

### Task 6: Graphics Bridge Adaptation
**Objective**: Adapt graphics bridge to consume Waydroid DMA-BUF buffers
**Files**: `android/mai-graphics-bridge/src/service.rs`, `android_dmabuf.rs`
**Dependency**: F1 complete
**Status**: PENDING

### Task 7: Window Bridge Adaptation
**Objective**: Map Waydroid foreign surfaces to MAI window handles
**Files**: `android/mai-window-bridge/src/wayland_foreign.rs`
**Dependency**: F1, F6
**Status**: PENDING

### Task 8: Registry Sync from Waydroid
**Objective**: Sync MAI registry with `waydroid app list`
**Files**: `android/mai-core/src/app_registry.rs`
**Dependency**: F1, F3
**Status**: PENDING

## Medium-Term Tasks (F5-F7)

### Task 9: Desktop Integration
**Objective**: MAI registry → LEOS Launcher integration
**Files**: `android/mai-core/`, `desktop/mark-launcher/`
**Dependency**: F4
**Status**: PENDING

### Task 10: GPU Acceleration Verification
**Objective**: Verify GPU acceleration with Waydroid
**Files**: `android/mai-graphics-bridge/`
**Dependency**: F6, physical/VM test environment
**Status**: BLOCKED (no test environment)

### Task 11: Security Policy Implementation
**Objective**: SELinux policy for MAI processes, udev rules for device access
**Files**: `android/mai-security-manager/`
**Dependency**: F1
**Status**: PENDING

## Long-Term Tasks (F8-F10)

### Task 12: Native Bridge (libndk_translation)
**Objective**: Build and package libndk_translation for ARM64 support
**Files**: `android/arm-translation/`
**Dependency**: F9
**Status**: PENDING (licensing investigation needed)

### Task 13: Image Update/Recovery
**Objective**: Integrate Waydroid image updates with MAI backup/recovery
**Files**: `core/mark-backup/`, `core/mark-recovery/`
**Dependency**: F1
**Status**: PENDING

### Task 14: Release Readiness
**Objective**: ISO build with Waydroid, installer integration
**Files**: ISO build scripts, `installer-gui/`
**Dependency**: F1-F13
**Status**: PENDING

## Critical Blockers

| Blocker | Impact | Resolution |
|---------|--------|------------|
| Waydroid not installed on host | Cannot verify runtime behavior | Install Waydroid in test environment |
| No GPU test environment | Cannot verify graphics | Physical/VM test with GPU |
| MSRV mismatch (rustc 1.89 vs gtk4 1.92) | Desktop crates fail to build | Upgrade toolchain or pin gtk4 |

## Success Criteria

Before considering migration complete:
- [ ] Waydroid adapter tested with real Waydroid CLI
- [ ] APK installation end-to-end works
- [ ] Registry syncs from Android PM
- [ ] Graphics acceleration verified
- [ ] Window integration works with Hyprland
- [ ] Security boundaries validated
- [ ] All tests pass with real Waydroid
