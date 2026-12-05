# MAI M3.1 — Process Monitor Report

## Executive Summary

This report documents the process monitoring implementation for Milestone 3.1,
which provides application process lifecycle monitoring for Android
applications running inside the Waydroid/LXC container.

**Status: PARTIALLY IMPLEMENTED — BASE STATE TRACKING IMPLEMENTED — CRASH DETECTION PLANNED**

## 1. Current State

Process monitoring is partially implemented through the existing
`mai-android-runtime` crate, which tracks application process state via the
`AppProcessState` enum:

- `Stopped` — Process not running
- `Starting` — Process starting (after `am start`)
- `Running` — Process running
- `Stopping` — Process stopping (after `am force-stop`)
- `Crashed` — Process crashed (detected but not yet automated)

The `AndroidRuntime` tracks process state transitions through its
`open_stream`/`stop_app_inner` methods, which call `am start`/`am force-stop`
inside the container and update the process state accordingly.

## 2. Files

| File | Status |
|------|--------|
| `android/mai-android-runtime/src/lib.rs` | **MODIFIED** — Process state tracking |

## 3. Process State Machine

The `AppProcessState` enum defines the OS-level process lifecycle:

```
Stopped ──(am start)──> Starting ──(am start success)──> Running
                                              │
                                              │(am force-stop)
                                              ▼
                                              Stopping ──(am force-stop success)──> Stopped
                                              │
                                              │(crash detected)
                                              ▼
                                              Crashed ──(restart)──> Starting
```

## 3. Gaps

### 3.1 No Automatic Crash Detection

Currently, `AppProcessState::Crashed` is defined but never automatically set.
The runtime has no mechanism to detect when an Android process crashes
unexpectedly. Crash detection requires:

1. Monitoring the Android process PID via `ps` or `/proc` inside the container
2. Detecting when the process exits unexpectedly
3. Transitioning the app state to `Crashed`
4. Releasing associated resources (audio stream, uinput association, window)

### 3.2 No Container Disconnection Detection

If the Waydroid/LXC container stops or crashes, running Android applications
are not detected as disconnected. Their state remains `Running` even though
the process no longer exists.

## 4. Planned Implementation

### 4.1 Process Monitoring Loop

A background task that periodically checks the status of each running Android
process:

```rust
pub async fn monitor_processes(
    runtime: Arc<AndroidRuntime>,
    interval: Duration,
) {
    let mut interval = tokio::time::interval(interval);
    loop {
        interval.tick().await;
        for app_id in runtime.list_apps().await {
            if let Ok(Some(pid)) = runtime.app_pid(&app_id).await {
                if !is_process_alive(pid) {
                    // Process crashed - transition to Crashed state
                    // Release resources
                }
            }
        }
    }
}
```

### 4.2 Container Disconnection Detection

Monitor the container process and detect when it stops:

```rust
pub async fn monitor_container(
    container_manager: Arc<AndroidContainerManager>,
) {
    // Monitor container state transitions
    // When container stops, mark all apps as Crashed
}
```

## 5. Resource Cleanup on Crash

When a process crashes, the following resources must be released:

1. PipeWire audio stream (via `close_stream`)
2. uinput device association (via `release_pressed` / device cleanup)
3. Wayland window (via `close_window`)
4. Pressed keys/buttons (via `release_pressed`)

## 6. WSL2 Limitations

- No Android container in WSL2 → process monitoring cannot be tested
- `lxc-attach` not available → `am` commands cannot be executed
- Process monitoring tests skip when no container is available

## 7. Tests

No dedicated tests for process monitoring exist yet. Planned tests:

| Test | Covers | Status |
|------|--------|--------|
| `test_process_crash_detection` | Crash detection via PID check | NOT STARTED |
| `test_container_disconnection` | Container stop detection | NOT STARTED |
| `test_resource_cleanup_on_crash` | Resource release on crash | NOT STARTED |

---

*Report generated: 2026-11-18*  
*MAI M3.1 Process Monitor Report*
