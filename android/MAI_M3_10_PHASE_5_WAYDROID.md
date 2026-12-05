# MAI M3.10 Phase 5 — Waydroid Deployment

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.9):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the Waydroid deployment for the selected Linux environment (native Linux on PHYSICALDRIVE1). No Waydroid installation was performed during this phase — all analysis is based on requirements research and the Phase 0 hardware audit findings.

## 2. Waydroid Requirements

### 2.1 Kernel Requirements

| Component | Required Config | WSL2 Status | Native Linux Status |
|-----------|--------------|-------------|---------------------|
| Binder IPC | `CONFIG_ANDROID_BINDER_IPC` | Not set | Installable |
| binderfs | `CONFIG_ANDROID_BINDERFS` | Not set | Installable |
| Ashmem | `CONFIG_ASHMEM` | Not set | Installable (optional) |
| User namespaces | `CONFIG_USER_NS` | y | y |
| cgroups | `CONFIG_CGROUPS` | y | y |

### 2.2 Package Requirements

| Package | Purpose |
|-----------|---------|
| waydroid | Container runtime |
| lxc | Linux containers (Waydroid dependency) |
| android-tools | adb, fastboot |
| dnsmasq | Networking |
| pipewire | Audio (may be needed) |
| python-gbinder | Binder Python bindings |
| libgbinder | Binder library |

### 2.3 Waydroid Installation Steps

```bash
# 1. Install packages
pacman -S waydroid lxc android-tools dnsmasq

# 2. Initialize container (downloads Android image)
waydroid container init

# 3. Start container
waydroid container start

# 4. Start session (in a separate terminal/session)
waydroid session start

# 5. Verify ADB connectivity
adb devices
```

## 3. Waydroid Graphics Configuration

Waydroid needs to share graphics buffers with the host compositor. Configuration:

```ini
# /var/lib/waydroid/waydroid.ini
[container]
...
# Graphics
graphics_driver = mesa
```

For DMA-BUF sharing with Hyprland:
- Waydroid runs its own SurfaceFlinger inside the container
- SurfaceFlinger produces buffers via gralloc/Hardware Composer
- Buffers are exported as DMA-BUF fds
- fds are passed to the host via Unix socket (MAI AndroidListener)

## 3.1 Waydroid + Hyprland Integration

Waydroid can run in two modes:

### Mode A: Waydroid session (full Android UI)
- Waydroid launches its own window manager (weston-based)
- Android apps appear in a window on the host desktop
- DMA-BUF buffers are shared via the host's Wayland socket

### Mode B: Waydroid container only (headless)
- Android system runs without UI
- Apps can be launched via `waydroid app launch`
- Buffers exported via custom agent (MAI Android Agent)

For MAI's purposes, Mode B is preferred — the MAI Android Agent acquires buffers and sends them to the host listener, bypassing Waydroid's own display.

## 4. Verification Checklist (To Be Performed After Installation)

| # | Check | Command | Expected Result |
|---|-------|---------|-----------------|
| 1 | Waydroid packages installed | `pacman -Q waydroid lxc` | Packages present |
| 2 | Kernel modules loaded | `lsmod | grep binder` | binder_linux loaded |
| 3 | Binder devices | `ls -la /dev/binder*` | /dev/binder present |
| 4 | Container init | `waydroid container init` | Android image downloaded |
| 5 | Container start | `waydroid container start` | Container running |
| 6 | Android boot | `waydroid session start` | Session active |
| 7 | ADB connectivity | `adb devices` | Device listed |
| 8 | Android API level | `adb shell getprop ro.build.version.sdk` | API level reported |
| 9 | Binder functionality | `adb shell service list` | Services listed |
| 10 | Graphics stack | `adb shell dumpsys SurfaceFlinger` | SurfaceFlinger running |
| 11 | Container lifecycle | `waydroid container stop` | Container stops cleanly |

## 4. Blockers (Current Environment)

| Blocker | Evidence | Resolution |
|-----------|----------|------------|
| No Waydroid installed | `which waydroid` → not found | Install on native Linux |
| No binder kernel module | `modprobe binder_linux` → fails | Install/load on native Linux |
| No ashmem kernel module | `modprobe ashmem_linux` → fails | Install/load on native Linux |
| No LXC | `which lxc` → not found | Install on native Linux |
| No adb | `which adb` → not found | Install android-tools on native Linux |
| WSL2 kernel lacks Android support | CONFIG_ANDROID_BINDER_IPC not set | Use native Linux kernel |

## 5. Files Created

- `android/MAI_M3_10_PHASE_5_WAYDROID.md` — this document

No source code changes in this phase.

## 6. Next Steps

1. Present Phases 0-5 to the user for approval.
2. Upon approval, proceed with Linux installation on PHYSICALDRIVE1.
3. Install kernel with binder support.
4. Install Waydroid and dependencies.
5. Initialize and start the Android container.
6. Verify Android boots and ADB connectivity.
7. Proceed to Phase 6 (MAI Android Agent Deployment).
