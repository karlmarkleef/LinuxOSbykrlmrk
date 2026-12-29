# M4.18.9B — APK Installation and Execution Results

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ⏳ PENDING — AWAITS ANDROID USERSPACE BOOT

---

## Executive Summary

APK installation and execution is pending Android userspace boot. All MAI host-side components are ready (140/140 tests passing). The pipeline is designed but requires a running Android container with binder, graphics, audio, and input services.

---

## 1. MAI APK Pipeline (Ready)

### Component Status
| Component | Status | Tests | Ready For |
|-----------|--------|-------|-----------|
| `mark-apk-inspector` | ✅ Complete | 9/9 | APK metadata extraction |
| `mai-package-manager` (host) | ✅ Complete | 10/10 | APK validation, install via container |
| `ApkInstaller` | ✅ Complete | 10/10 | `pm install` via `lxc-attach` |
| `mai-android-runtime` | ✅ Complete | 11/11 | `am start` via container |
| `mai-graphics-bridge` | ✅ Complete | 63/63 | DMA-BUF import/Wayland |
| `mai-window-bridge` | ✅ Complete | 7/7 | Window lifecycle |
| `mai-input-bridge` | ✅ Complete | 13/13 | Input routing |
| `mai-audio-bridge` | ✅ Complete | 15/15 | Audio routing |

---

## 2. APK Execution Pipeline (Designed)

### Complete Flow
```
APK File (User)
    │
    ▼
APK Inspector (mark-apk-inspector) ✅
    │  - Extract package name
    │  - Detect ABIs
    │  - Check ARM translation need
    │  - Validate structure
    ▼
APK Validator (validate_apk) ✅
    │  - Verify without container
    │  - Check signatures (future)
    │  - Detect ARM translation need
    ▼
APK Installer (pm install) ⏳
    │  - Copy APK to container /tmp/
    │  │  lxc-attach -n marklinux-android -- pm install -r /tmp/app.apk
    │  ▼
    ▼
Package Manager (Registry) ✅
    │  - Register package metadata
    │  - Track install state
    ▼
Android Runtime (AndroidRuntime) ⚠️
    │  - launch_app() → lxc-attach am start
    │  - stop_app() → lxc-attach am force-stop
    │  - Graphics surface reservation
    ▼
Android Userspace (ART) ⏳
    │  - ART runtime (libart.so)
    │  - Bionic libc (libc.so)
    │  - Android Framework (framework.jar)
    │  - System Server (ActivityManager, PackageManager, etc.)
    ▼
Binder IPC ⏳
    │  - binderfs mount
    │  - servicemanager running
    ▼
Graphics Pipeline ⏳
    │  SurfaceFlinger → Gralloc (GBM) → DMA-BUF
    │  DMA-BUF → vsock → MAI Graphics Bridge
    ▼
Audio ⏳
    │  AudioFlinger → vsock → PipeWire
    ▼
Input ⏳
    │  InputDispatcher → vsock → uinput
    ▼
LEOS Window ✅ Ready
    │  Wayland window via Graphics Bridge
```

---

## 3. Test APK Selection

### Criteria for First APK
- Small (< 5 MB)
- Single ABI (x86_64 preferred)
- No ARM translation needed
- Minimal permissions
- Open source / freely distributable
- Simple Activity (no complex services)

### Candidate APKs
| APK | Size | ABI | Source |
|-----|------|-----|--------|
| `HelloWorld` (custom) | ~100 KB | x86_64 | Build from source |
| `Termux` | ~10 MB | x86_64 | F-Droid |
| `Simple Calculator` | ~500 KB | x86_64 | AOSP samples |
| `Android Jetpack Compose Sample` | ~2 MB | x86_64 | Google samples |

**Recommended:** Build a minimal `HelloWorld` APK with single Activity for first test.

---

## 4. Execution Verification Checklist

### Minimum Viable Success
- [ ] APK installs without error (`pm install` returns 0)
- [ ] App appears in `pm list packages`
- [ ] `am start` returns PID
- [ ] Process visible in `ps` inside container
- [ ] App process stays alive > 10 seconds

### Graphics Success
- [ ] SurfaceFlinger creates DMA-BUF
- [ ] DMA-BUF received via vsock
- [ ] `GraphicsBridge::import_dmabuf()` succeeds
- [ ] Wayland surface created via `zwp_linux_dmabuf_v1`
- [ ] Frame appears on Hyprland desktop
- [ ] 60 FPS sustained for 30 seconds

### Full Integration
- [ ] APK → Install → Launch → Window → Input → Audio all work
- [ ] App appears in LEOS Launcher
- [ ] Multiple apps can run simultaneously
- [ ] App pause/resume/stop works
- [ ] Uninstall removes app cleanly

---

## 5. Evidence Required for Success Declaration

### Must Capture (Automated)
```bash
# Installation proof
lxc-attach -n marklinux-android -- pm install -r /tmp/test.apk
lxc-attach -n marklinux-android -- pm list packages | grep com.test.app

# Launch proof
lxc-attach -n marklinux-android -- am start -n com.test.app/.MainActivity
lxc-attach -n marklinux-android -- ps -A | grep com.test.app

# Graphics proof (host side)
# Log from MAI Graphics Bridge:
# "import_dmabuf: surface_id=1, format=ARGB8888, 1920x1080"
# "present_android_buffer: surface_id=1, frame=1"
# Wayland: "wl_surface.commit surface_id=1"

# Process proof
lxc-attach -n marklinux-android -- ps -A | grep com.test.app
# Should show: u0_a123  1234  com.test.app

# Binder proof
lxc-attach -n marklinux-android -- service list | head -20
# Should show: activity, package, window, input, audio, etc.
```

### Evidence Artifacts to Archive
| Artifact | Format | Location |
|----------|--------|----------|
| Installation log | Text | `logs/install_<timestamp>.log` |
| Launch log | Text | `logs/launch_<timestamp>.log` |
| Graphics frames | Video/PNG | `logs/frames/frame_0001.png` |
| System logs | Text | `logs/logcat_<timestamp>.txt` |
| Performance metrics | JSON | `metrics/perf_<timestamp>.json` |

---

## 6. Risk Mitigation

| Risk | Probability | Impact | Mitigation |
|------|-------------|--------|------------|
| APK install fails | Medium | High | Test with simple APK first |
| SurfaceFlinger not producing DMA-BUF | High | High | Verify Gralloc GBM build |
| vsock DMA-BUF transfer fails | High | High | Test vsock loopback first |
| Window not appearing on Hyprland | Medium | High | Test Weston headless first |
| Input not routing | Medium | Medium | Test uinput in container |
| Audio not working | Medium | Medium | Test PipeWire in container |

---

## 7. Go/No-Go Decision Points

| Gate | Criteria | Go/No-Go |
|------|----------|----------|
| **Android Userspace Boot** | `init`, `zygote`, `system_server` running | Go / No-Go |
| **SurfaceFlinger** | DMA-BUF via vsock received | Go / No-Go |
| **APK Install** | `pm install` succeeds, package listed | Go / No-Go |
| **App Launch** | `am start` returns PID, process alive | Go / No-Go |
| **Window Display** | Wayland surface on Hyprland desktop | **FINAL GO** |

---

## 8. Next Steps

1. **Deploy kernel** to LEOS target and boot
2. **Mount binderfs** on LEOS target
3. **Configure container** with binder mounts
4. **Build minimal AOSP** userspace
5. **Provision container** with Android userspace
6. **Start Android init** in container
7. **Validate SurfaceFlinger** DMA-BUF production
8. **Select test APK** and execute pipeline
9. **Verify end-to-end** graphics + input + audio

---