# M4.18.7 — First APK Execution Plan

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ PLAN DOCUMENTED

---

## Executive Summary

This document provides a technically realistic, milestone-driven plan for executing the first real Android APK through the MAI/LEOS integration stack. The plan is organized into milestones with clear prerequisites, success criteria, and verification steps.

---

## Prerequisites Matrix

| # | Requirement | Status | Blocker |
|---|-------------|--------|---------|
| 1 | Android userspace (ART, Bionic, Framework) | ❌ Missing | Build AOSP minimal |
| 2 | LXC container with Android userspace | ❌ Missing | Provision container |
| 3 | Binder kernel support | ❌ Missing | Rebuild kernel with `CONFIG_ANDROID_BINDER_IPC=y` |
| 4 | LXC container provisioned | ❌ Missing | Provision Waydroid/custom |
| 5 | Wayland compositor | ❌ Missing | Install Weston/WayVNC |
| 6 | Graphics dependencies | ✅ Done | libgbm-dev, libdrm-dev installed |
| 7 | vsock for DMA-BUF/audio/input/Binder | ⚠️ Partial | Need container vsock |
| 8 | Android userspace build | ❌ Missing | Build AOSP minimal |

---

## Execution Pipeline

### Complete Pipeline Flow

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
Android Runtime (AndroidRuntime) ⚠️ Host-side ready
    │  - launch_app() → lxc-attach am start
    │  - stop_app() → lxc-attach am force-stop
    │  - Graphics surface reservation
    ▼
Android Userspace (ART) ❌ MISSING
    │  - ART runtime (libart.so)
    │  - Bionic libc (libc.so)
    │  - Android Framework (framework.jar)
    │  - System Server (ActivityManager, PackageManager, etc.)
    ▼
Binder IPC ❌
    │  - binderfs mount
    │  │  binderfs kernel module
    ▼
Graphics Pipeline ❌
    │  SurfaceFlinger → Gralloc (GBM) → DMA-BUF
    │  │  DMA-BUF → vsock → MAI Graphics Bridge
    ▼
Audio ❌
    │  AudioFlinger → vsock → PipeWire
    ▼
Input ❌
    │  InputDispatcher → vsock → uinput
    ▼
LEOS Window ✅ Ready
    │  Wayland window via Graphics Bridge
```

---

## Milestone Breakdown

### Milestone 1: Infrastructure Foundation (Week 1-2)
| Task | Status | Owner |
|------|--------|-------|
| Expand H: drive to ≥ 350 GiB | ❌ Pending | Infrastructure |
| Install system graphics libs | ✅ Done | libgbm-dev, libdrm-dev, libwayland-dev |
| Install Weston compositor | ❌ Pending | `apt install weston` |
| Install LXC + configure lxcbr0 | ❌ Pending | `apt install lxc; lxc-net start` |
| Build custom kernel with Binder | ❌ Pending | `CONFIG_ANDROID_BINDER_IPC=y` |

### Milestone 2: Android Userspace Provisioning (Week 2-4)
| Task | Status | Dependencies |
|------|--------|--------------|
| Clone 46 AOSP modules | ❌ | Storage ≥ 350 GiB |
| Build minimal AOSP (46 modules) | ❌ | Storage, kernel |
| Create system.img / vendor.img | ❌ | Build output |
| Provision LXC container | ❌ | LXC, images |
| Configure binderfs in container | ❌ | Kernel, container config |
| Configure vsock for DMA-BUF/audio/input | ❌ | Container config |

### Milestone 3: Android Userspace Boot (Week 4-5)
| Task | Success Criteria |
|------|------------------|
| LXC container starts | `lxc-start -n marklinux-android` succeeds |
| Android init runs | `lxc-attach -n android -- ps` shows init, zygote |
| System Server starts | `lxc-attach -n android -- pm list packages` works |
| SurfaceFlinger runs | `lxc-attach -n android -- dumpsys SurfaceFlinger` shows compositor |
| Binder works | `lxc-attach -n android -- service list` shows services |

### Milestone 4: Graphics Integration (Week 5-6)
| Task | Success Criteria |
|------|------------------|
| SurfaceFlinger → DMA-BUF | DMA-BUF fd received via vsock |
| MAI Graphics Bridge receives DMA-BUF | `import_dmabuf()` succeeds |
| Wayland surface created | `zwp_linux_dmabuf_v1` import works |
| Hyprland composites surface | Window appears on LEOS desktop |
| Frame submission loop | Continuous frames at 60fps |

### Milestone 5: End-to-End APK Execution (Week 6-7)
| Step | Verification |
|------|--------------|
| 1. User selects APK in LEOS File Manager | File chosen |
| 2. MAI validates APK | `validate_apk()` returns `ApkValidationResult` |
| 3. MAI installs APK | `pm install -r` succeeds in container |
| 4. Package registered | `PackageManager` + `AppRegistry` updated |
| 5. App appears in LEOS Launcher | Registry query shows app |
| 5. User launches app | `StartApp` → `am start` succeeds |
| 6. Activity launches | `am start` returns PID |
| 7. SurfaceFlinger produces frame | DMA-BUF received via vsock |
| 7. Window appears on LEOS desktop | Wayland surface visible |
| 8. Input works | Touch/keyboard → Android app |
| 9. Audio works | AudioFlinger → vsock → PipeWire |

---

## First APK Execution - Step by Step

### Step 1: APK Selection
```
User Action: Right-click APK in LEOS File Manager → "Install with MAI"
    ↓
MAI validates APK via validate_apk() → ApkValidationResult
    - package_name: com.example.app
    - supported_abis: ["x86_64"]
    - needs_arm_translation: false
```

### Step 2: Installation
```
MAI PackageManager → ApkInstaller.install_apk()
    │
    ├── copy_to_container("/tmp/app.apk")  ← lxc-attach stdin pipe
    │
    ├── lxc-attach -n android -- pm install -r /tmp/app.apk
    │       └── Returns: Success/Failure + stderr
    │
    ├── pm list packages | grep com.example.app
    │       └── Verifies installation
    │
    └── Returns PackageInfo (registered in AppRegistry)
```

### Step 3: Launch
```
User clicks app in LEOS Launcher
    ↓
LEOS Launcher → MAI Runtime → StartApp(AppId)
    │
    ├── MaiRuntime.send_command(StartApp(app_id))
    ├── MaiRuntime.process_commands() → handle_command(Start)
    │       └── AndroidRuntimeDriver.launch_app()
    │           └── AndroidRuntime.launch_app_inner()
    │               ├── lxc-attach -n android -- am start -n pkg/activity
    │               ├── Parse PID from output
    │               ├── Create PipeWire audio stream
    │               ├── Associate uinput device
    │               ├── Create Wayland window (WindowBridge)
    │               ├── Reserve graphics surface ID
    │               └── Store AppProcessInfo
    │
    └── Returns PID (or ResourceUnavailable)
```

### Step 4: Graphics Pipeline
```
Android App renders frame
    │
    ▼
SurfaceFlinger composites layer
    │
    ▼
SurfaceFlinger requests buffer from Gralloc (GBM)
    │
    ▼
Gralloc allocates BO → DMA-BUF fd
    │
    ▼
SurfaceFlinger imports BO into composition
    │
    ▼
On frame commit, SurfaceFlinger sends DMA-BUF to MAI
    │
    ▼
6a. Via vsock: sendmsg(fd, SCM_RIGHTS) + metadata
    │
    ▼
7. Host receives: recvmsg() → DMA-BUF fd + metadata
    │
    ▼
8. GraphicsBridge::import_dmabuf() → GBM BO
    │
    ▼
9. WaylandSurface::submit_dmabuf() → zwp_linux_dmabuf_v1
    │
    ▼
10. wl_surface.attach() + wl_surface.damage() + wl_surface.commit()
    │
    ▼
11. Hyprland composites → Display
```

### Synchronization (Fences)

**Android Side:**
```c
// SurfaceFlinger creates sync fence
int fence_fd = sync_fence_create("MAI-Frame-Fence");
// Pass fence_fd with DMA-BUF metadata
```

**Host Side:**
```rust
// Wait for fence before presenting
let fence = OwnedFd::from(fence_fd);
fence.wait().await?;  // Or poll for POLLIN
// Then present to Wayland
```

---

## Success Criteria Checklist

### Minimum Viable Success (Week 6)
- [ ] APK installs without error (`pm install` returns 0)
- [ ] App appears in `pm list packages`
- [ ] `am start` returns PID
- [ ] Process visible in `ps` inside container
- [ ] App process stays alive > 10 seconds

### Graphics Success (Week 6-7)
- [ ] SurfaceFlinger creates DMA-BUF
- [ ] DMA-BUF received via vsock on host
- [ ] `GraphicsBridge::import_dmabuf()` succeeds
- [ ] Wayland surface created via `zwp_linux_dmabuf_v1`
- [ ] Frame appears on Hyprland desktop
- [ ] 60 FPS sustained for 30 seconds

### Full Integration (Week 7)
- [ ] APK → Install → Launch → Window → Input → Audio all work
- [ ] App appears in LEOS Launcher
- [ ] Multiple apps can run simultaneously
- [ ] App pause/resume/stop works
- [ ] Uninstall removes app cleanly

---

## Evidence Required for Success Declaration

### Must Capture (Automated)
```bash
# Installation proof
lxc-attach -n android -- pm install -r /tmp/test.apk
lxc-attach -n android -- pm list packages | grep com.test.app

# Launch proof
lxc-attach -n android -- am start -n com.test.app/.MainActivity
lxc-attach -n android -- ps -A | grep com.test.app

# Graphics proof (host side)
# Log from MAI Graphics Bridge:
# "import_dmabuf: surface_id=1, format=ARGB8888, 1920x1080"
# "present_android_buffer: surface_id=1, frame=1"
# Wayland: "wl_surface.commit surface_id=1"

# Process proof
lxc-attach -n android -- ps -A | grep com.test.app
# Should show: u0_a123  1234  com.test.app

# Binder proof
lxc-attach -n android -- service list | head -20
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

## Risk Mitigation

| Risk | Probability | Impact | Mitigation |
|------|-------------|--------|------------|
| AOSP build fails | Medium | High | Document exact steps, retry with clean |
| Kernel Binder missing | High | Critical | Pre-verify kernel config |
| Graphics not working | High | High | Test with Weston first |
| Binder IPC fails | High | Critical | Test binderfs early |
| Storage runs out | Medium | High | Monitor `df -h` during build |
| Container won't boot | Medium | High | Test with minimal init first |

---

## Go/No-Go Decision Points

| Gate | Criteria | Go/No-Go |
|-------|----------|----------|
| **Storage** | H: ≥ 350 GiB free | Go / No-Go |
| **Kernel** | Binder config verified | Go / No-Go |
| **AOSP Build** | system.img + vendor.img created | Go / No-Go |
| **Container** | Boots to init, zygote runs | Go / No-Go |
| **System Server** | `pm list packages` works | Go / No-Go |
| **SurfaceFlinger** | DMA-BUF via vsock received | Go / No-Go |
| **First APK** | Installs, launches, window appears | **FINAL GO** |

---

## Next Milestone (M4.18.8)

**Focus:** Infrastructure Provisioning
1. Authorize H: drive expansion (350+ GiB)
2. Build custom kernel with Binder support
3. Install Weston compositor
2. Provision LXC container
3. Clone AOSP 46 modules
4. Build minimal Android userspace

**Estimated Timeline:** 4-6 weeks to first APK execution
**Risk Level:** Medium (storage and kernel are primary risks)