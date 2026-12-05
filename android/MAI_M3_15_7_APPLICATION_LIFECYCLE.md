# MAI M3.15.7 — Application Lifecycle Management

**Status:** PLANNED — SOURCE EXISTS, NOT RUNTIME TESTED  
**Date:** 2026-11-20  
**Dependency:** Arch Linux installed inside marklinux-main VM, Android container (Waydroid), MAI Runtime Manager

---

## 1. Scope

Implement MAI Application Lifecycle Manager: discover, launch, monitor, background, resume, terminate, recover from crashes.

## 2. Existing Implementation

The `mai-android-runtime` crate already implements `AndroidRuntime` with `AndroidRuntimeDriver` trait:

| Feature | Status | Notes |
|---------|--------|-------|
| Application discovery | PARTIAL | App registration via apps map |
| Application launch | IMPLEMENTED (not runtime tested) | `am start` via lxc-attach |
| Application startup | IMPLEMENTED | Process state tracking |
| Activity state | PARTIAL | AppProcessState enum |
| Background state | PARTIAL | pause_app/resume_app |
| Application termination | IMPLEMENTED (not runtime tested) | `am force-stop` via lxc-attach |
| Crash reporting | NOT IMPLEMENTED | No crash detection |
| Runtime disconnection | PARTIAL | Returns ResourceUnavailable when no container |

## 3. Application Lifecycle Design

```rust
pub enum AppProcessState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Crashed,
}

pub struct AppProcessInfo {
    pub app_id: AppId,
    pub pid: Option<u32>,
    pub state: AppProcessState,
    pub window_id: Option<WindowId>,
    pub audio_route: Option<AudioRoute>,
    pub input_route: Option<InputRoute>,
    pub graphics_surface_id: Option<u64>,
    pub started_at: Option<SystemTime>,
    pub stopped_at: Option<SystemTime>,
}
```

## 4. Boundaries Maintained

| Boundary | Description |
|----------|-------------|
| Linux processes | Host-side MAI processes |
| Android application processes | ART processes inside container |
| Android activities | Activities within Android app processes |
| MAI-managed desktop windows | Wayland surfaces created by Hyprland |

## 5. Tests Required

| Test | Description |
|------|-------------|
| Launch without container | Return ResourceUnavailable |
| Launch app | Register app, set state to Running |
| Stop app | Set state to Stopped |
| Pause/resume | Transition between Running and Stopping |
| App PID lookup | Return pid or AppNotFound |
| Launch without container | Return ResourceUnavailable |
| Present buffer without graphics service | Return ResourceUnavailable |
| Present buffer with mismatched surface ID | Return ConfigError |

## 6. Critical Requirement

**Do not claim that an application launched if the Android runtime did not execute it.** Launch must be verified via `am start` success and PID tracking.

## 7. Files Created

- `android/MAI_M3_15_7_APPLICATION_LIFECYCLE.md` — this document

No source code changes in this phase.