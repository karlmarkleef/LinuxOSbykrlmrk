# M4.18.9B — LEOS Desktop Integration Results

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ⏳ DESIGNED — AWAITS APK EXECUTION

---

## Executive Summary

LEOS desktop integration for Android applications is fully designed in the MAI architecture. Integration requires successful APK execution first. All host-side components are implemented and tested.

---

## 1. Integration Architecture

### MAI → LEOS Desktop Flow
```
Android App (Container)
    │
    ▼
SurfaceFlinger → Gralloc (GBM) → DMA-BUF
    │
    ▼
vsock (Port 10001) → MAI Graphics Bridge
    │
    ▼
MAI Graphics Bridge → Wayland (zwp_linux_dmabuf_v1)
    │
    ▼
Hyprland Compositor → LEOS Desktop Window
    │
    ▼
LEOS Window Manager → App Entry in Launcher
```

### MAI Components (All Ready)
| Component | Role | Status |
|-----------|------|--------|
| `mai-graphics-bridge` | DMA-BUF import, Wayland surface submission | ✅ 63/63 tests |
| `mai-window-bridge` | Window lifecycle, Hyprland integration | ✅ 7/7 tests |
| `mai-input-bridge` | Input event routing to container | ✅ 13/13 tests |
| `mai-audio-bridge` | Audio stream routing to PipeWire | ✅ 15/15 tests |
| `mai-core` (AppRegistry) | Persistent app metadata | ✅ 21/21 tests |
| `mai-package-manager` | APK install/launch coordination | ✅ 10/10 tests |

---

## 2. Launcher Integration

### App Registration Flow
```
1. APK installed via MAI PackageManager
       │
       ▼
2. AppRegistry.register_package() called
       │  - package_name
       │  - label (from APK)
       │  - icon (from APK)
       │  - launchable_activity
       │  - supported_abis
       ▼
3. LEOS Launcher queries AppRegistry
       │  - get_launchable_apps()
       │  - get_app_icon()
       │  - get_app_label()
       ▼
4. Launcher displays app entry
       │
       ▼
5. User clicks app entry
       │
       ▼
6. Launcher → MAI Runtime → StartApp(AppId)
       │
       ▼
7. AndroidRuntimeDriver.launch_app()
       │  - lxc-attach am start
       │  - Create Wayland window
       │  - Reserve graphics surface
       │  - Create audio/input streams
```

### AppRegistry Schema (v1)
```json
{
  "package_name": "com.example.app",
  "version_code": 1,
  "version_name": "1.0",
  "label": "Example App",
  "icon_path": "/var/lib/mai/icons/com.example.app.png",
  "launchable_activity": "com.example.app/.MainActivity",
  "supported_abis": ["x86_64"],
  "install_state": "Installed",
  "install_time": "2026-12-07T12:00:00Z",
  "last_launch_time": null,
  "categories": ["LAUNCHER"]
}
```

---

## 3. Window Management

### Per-App Window Architecture
```
LEOS Window (Wayland)
    │
    ├── Title Bar (LEOS native)
    ├── Content Area (Android DMA-BUF via zwp_linux_dmabuf_v1)
    │     │
    │     └── SurfaceFlinger frame → DMA-BUF → Wayland surface
    │
    ├── Input Forwarding (MAI Input Bridge → vsock → uinput)
    ├── Audio Forwarding (MAI Audio Bridge → vsock → PipeWire)
    └── Lifecycle (MAI Runtime → am start/stop)
```

### Window States
| State | MAI Action | Android Action |
|-------|------------|----------------|
| Created | `WindowBridge.create_window()` | `am start` |
| Visible | `GraphicsBridge.present_android_buffer()` | SurfaceFlinger renders |
| Focused | `InputBridge.forward_focus()` | Activity gains focus |
| Minimized | `WindowBridge.minimize()` | `am move-task-to-back` |
| Closed | `WindowBridge.close()` + `AndroidRuntime.stop_app()` | `am force-stop` |

---

## 4. Input Integration

### Input Flow
```
LEOS Input (libinput/Wayland)
    │
    ▼
MAI Input Bridge
    │  - Translate Wayland events → Android events
    │  - Key codes: Linux → Android
    │  - Touch coordinates: Window-local → Screen
    ▼
vsock (Port 10003)
    │
    ▼
Container uinput device
    │
    ▼
Android InputDispatcher → InputReader → Application
```

### Input Mappings
| Linux/Wayland | Android |
|---------------|---------|
| `KEY_A` | `KEYCODE_A` (29) |
| `KEY_ENTER` | `KEYCODE_ENTER` (66) |
| `KEY_ESC` | `KEYCODE_BACK` (4) |
| `BTN_LEFT` (touch) | `ACTION_DOWN` / `ACTION_UP` |
| `ABS_X`, `ABS_Y` | Touch coordinates |

---

## 5. Audio Integration

### Audio Flow
```
Android AudioFlinger (Container)
    │
    ▼
AudioTrack / AudioRecord
    │
    ▼
vsock (Port 10002) → MAI Audio Bridge
    │  - PCM stream framing
    │  - Sample rate conversion
    │  - Channel mapping
    ▼
PipeWire (Host)
    │
    ▼
LEOS Audio Output / Input
```

### Audio Formats
| Parameter | Value |
|-----------|-------|
| Sample Rate | 48 kHz |
| Format | S16_LE / FLOAT |
| Channels | Stereo (2) |
| Buffer | 1024 frames |

---

## 6. App Lifecycle Management

### MAI Runtime State Machine
```
AppState::NotInstalled
    │ install_apk()
    ▼
AppState::Installed (registered in AppRegistry)
    │ launch_app()
    ▼
AppState::Running (PID tracked, window created)
    │ pause_app()
    ▼
AppState::Paused (window hidden, process alive)
    │ resume_app()
    ▼
AppState::Running
    │ stop_app()
    ▼
AppState::Stopped (process killed, window closed)
    │ uninstall()
    ▼
AppState::NotInstalled (removed from AppRegistry)
```

### State Persistence
- AppRegistry persists to JSON on every state change
- Atomic writes with fsync
- Recovery on MAI startup: loads all installed apps
- LEOS Launcher reads from AppRegistry on startup

---

## 7. Multi-App Support

### Concurrent Apps
| Limit | Implementation |
|-------|----------------|
| Max concurrent | Unlimited (resource-bound) |
| Surface allocation | Per-app surface_id in GraphicsBridge |
| Input routing | Per-app vsock connection |
| Audio streams | Per-app PipeWire stream |
| Binder | Shared binderfs, per-app UID |

### Resource Isolation
- Each app gets unique surface_id
- Input events tagged with target surface_id
- Audio streams isolated per app
- Binder calls include calling UID

---

## 8. Current Blocker

| Blocker | Severity | Resolution |
|---------|----------|------------|
| **Android userspace not running** | CRITICAL | Boot Android in container |
| **No DMA-BUF from SurfaceFlinger** | CRITICAL | Build AOSP graphics stack |
| **No vsock DMA-BUF channel** | CRITICAL | Verify vsock in container |

---

## 9. Next Steps

1. **Execute APK** successfully (see APK_INSTALLATION_AND_EXECUTION_RESULTS.md)
2. **Verify window appears** on Hyprland desktop
3. **Test input forwarding** (touch, keyboard)
4. **Test audio playback** (simple tone)
5. **Register app in Launcher** (AppRegistry)
6. **Test lifecycle** (pause, resume, stop, relaunch)
7. **Test multi-app** (2+ apps simultaneously)

---