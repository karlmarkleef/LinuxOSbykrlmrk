# MARK LINUX — ANDROID DESKTOP INTEGRATION (MAI) IMPLEMENTATION PLAN

## Project Overview

**Goal**: Build a native desktop integration architecture for Android applications, inspired by ChromeOS ARC integration. Each Android application must appear as an independent desktop window inside the Mark Linux Hyprland environment.

**Target Architecture**: Wayland-based (Hyprland compositor) + Waydroid container + custom bridges

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                         MARK LINUX DESKTOP (Hyprland)                       │
├─────────────────────────────────────────────────────────────────────────────┤
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐   │
│  │  Android App │  │  Android App │  │  Android App │  │  Android App │   │
│  │  (Window 1)  │  │  (Window 2)  │  │  (Window 3)  │  │  (Window 4)  │   │
│  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘   │
│         │                │                │                │             │
│         ▼                ▼                ▼                ▼             │
│  ┌────────────────────────────────────────────────────────────────────┐  │
│  │                    MAI WINDOW BRIDGE                               │  │
│  │  Wayland surfaces ↔ Android SurfaceControl / SurfaceFlinger       │  │
│  └────────────────────────────┬──────────────────────────────────────┘  │
│                               │                                        │
│  ┌────────────────────────────┼────────────────────────────────────┐  │
│  │         MAI CORE           │         MAI INPUT BRIDGE           │  │
│  │  Runtime & App Lifecycle   │  Wayland ↔ Android Input Events   │  │
│  └──────────────┬──────────────┴────────────────┬──────────────────┘  │
│                 │                                │                     │
│  ┌──────────────▼──────────────┐  ┌────────────▼──────────────┐       │
│  │    MAI GRAPHICS BRIDGE      │  │   MAI CLIPBOARD BRIDGE    │       │
│  │  GPU/DRM/Vulkan/EGL/GLES    │  │  Android ↔ Wayland Clipboard│       │
│  └──────────────┬──────────────┘  └────────────┬──────────────┘       │
│                 │                                │                     │
│  ┌──────────────▼──────────────┐  ┌────────────▼──────────────┐       │
│  │   MAI NOTIFICATION BRIDGE   │  │     MAI AUDIO BRIDGE      │       │
│  │  Android ↔ Wayland Notif.   │  │  Android Audio ↔ PipeWire   │       │
│  └──────────────┬──────────────┘  └────────────┬──────────────┘       │
│                 │                                │                     │
│  ┌──────────────▼──────────────┐  ┌────────────▼──────────────┐       │
│  │    MAI PACKAGE MANAGER      │  │     MAI SECURITY MANAGER  │       │
│  │  APK Install/Remove/Update  │  │  Isolation / Permissions   │       │
│  └──────────────┬──────────────┘  └────────────┬──────────────┘       │
│                 │                                │                     │
│  ┌──────────────▼───────────────────────────────▼──────────────────┐  │
│  │                      MAI ANDROID PLATFORM                        │  │
│  │  Waydroid Container / LXC / KVM  │  Android 13+ / AOSP / Lineage │  │
│  └──────────────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Component Specifications

### 1. MAI Core (mai-core)
**Runtime & Application Lifecycle Manager**

**Responsibilities:**
- Android application lifecycle management (launch, pause, resume, stop)
- Process isolation and sandboxing
- Application state persistence (save/restore on window close/reopen)
- Inter-process communication with bridges
- Application metadata management (icons, names, categories)
- Startup/shutdown sequencing

**Key APIs:**
```rust
pub struct AndroidApp {
    pub package_name: String,
    pub activity_name: String,
    pub window_id: Option<WindowId>,
    pub state: AppState,
    pub icon: Option<Icon>,
    pub metadata: AppMetadata,
}

pub enum AppState {
    Stopped,
    Starting,
    Running,
    Paused,
    Resumed,
    Stopping,
}
```

**Implementation Priority**: HIGH (core of the system)

---

### 2. MAI Android Platform (mai-android-platform)
**AOSP / Waydroid Container Management**

**Responsibilities:**
- Waydroid/LXC container lifecycle
- Android system image management (download, verify, patch)
- Container networking (bridge, DNS, port forwarding)
- Root filesystem overlay management
- Android property system integration
- SELinux policy management

**Key Decisions:**
- **Base**: Waydroid (LineageOS-based AOSP) + custom patches
- **Container Runtime**: LXC with systemd-nspawn fallback
- **Graphics**: virtio-gpu / virtio-gpu-native-context for GPU passthrough
- **Audio**: PipeWire + PulseAudio in container
- **Storage**: 9p/virtio-fs for host data sharing

---

### 3. MAI Window Bridge (mai-window-bridge)
**Android-to-Wayland Window Integration**

**This is the CRITICAL component** - enables each Android app as independent Wayland window.

**Architecture Options:**

| Approach | Pros | Cons |
|----------|------|------|
| **SurfaceControl + Wayland Foreign** | Native, low latency, per-app surfaces | Complex, requires Android 10+ |
| **SurfaceFlinger → Wayland Export** | Compatible with older Android | Higher latency, less control |
| **virtio-gpu + Wayland DRM** | Native GPU sharing, good for games | Complex setup |

**Chosen Approach: SurfaceControl + Wayland Foreign (primary) + fallback**

**Key Components:**
1. **SurfaceControl Client** (Android side) - creates surfaces per app
2. **Wayland Foreign Registry** (Host side) - imports surfaces as Wayland toplevels
2. **Surface Sync Protocol** - syncs buffer damage, resize, position
3. **Input Injection** - forwards Wayland input to Android InputManager

**Key APIs:**
```rust
pub struct AndroidSurface {
    pub surface_control: SurfaceControl,
    pub wayland_surface: Option<wl_surface>,
    pub size: Size,
    pub scale_factor: f32,
    pub transform: Transform,
}

pub trait WindowBridge {
    fn create_surface(&mut self, app_id: &str, size: Size) -> Result<AndroidSurface>;
    fn resize(&mut self, surface: &AndroidSurface, size: Size) -> Result<()>;
    fn set_position(&mut self, surface: &AndroidSurface, pos: Position) -> Result<()>;
    fn set_visibility(&mut self, surface: &AndroidSurface, visible: bool) -> Result<()>;
    fn destroy_surface(&mut self, surface: AndroidSurface) -> Result<()>;
}
```

---

### 4. MAI Input Bridge (mai-input-bridge)
**Wayland ↔ Android Input Events**

**Responsibilities:**
- Wayland pointer/keyboard/touch → Android InputManager
- Android key events → Wayland key events
- Touch gesture translation (scroll, pinch, swipe)
- IME (Input Method Editor) integration
- Gamepad/Joystick support

**Key Components:**
```rust
pub struct InputEvent {
    pub event_type: InputEventType,
    pub timestamp: SystemTime,
    pub device_id: u32,
    pub data: InputData,
}

pub enum InputEventType {
    Key { key: KeyCode, state: KeyState },
    Pointer { x: f32, y: f32, pressure: f32 },
    Touch { contacts: Vec<TouchContact> },
    Axis { axis: Axis, value: f32 },
}
```

---

### 5. MAI Notification Bridge (mai-notification-bridge)
**Android Notifications → Wayland/Desktop Notifications**

**Responsibilities:**
- Android NotificationListenerService → D-Bus/Wayland notifications
- Notification actions (reply, dismiss, actions) → Android
- Notification grouping/channels
- Badge counts

---

### 6. MAI Clipboard Bridge (mai-clipboard-bridge)
**Shared Clipboard (Android ↔ Wayland)**

**Responsibilities:**
- Text/HTML/Image clipboard sync
- Primary/Clipboard selection handling
- MIME type negotiation
- Large data streaming (files)

---

### 7. MAI Graphics Bridge (mai-graphics-bridge)
**GPU/DRM/Vulkan/EGL/GLES Integration**

**Responsibilities:**
- virtio-gpu / virgl / Venus driver setup
- EGL/GLES/Vulkan context sharing
- Buffer allocation (dmabuf/dma-buf)
- HDR/Color management
- Presentation timing

---

### 8. MAI Clipboard Bridge (mai-clipboard-bridge)
**Shared Clipboard (Android ↔ Wayland)**

---

### 9. MAI Audio Bridge (mai-audio-bridge)
**Android Audio ↔ PipeWire/PulseAudio**

---

### 10. MAI Package Manager (mai-package-manager)
**APK Installation, Removal, Updates**

**Builds on existing `apk-installer` crate**

---

### 11. MAI Security Manager (mai-security-manager)
**Process Isolation & Permission Management**

---

## Implementation Phases

### Phase 1: Foundation (Weeks 1-3)
- [ ] MAI Core skeleton with app lifecycle
- [ ] Waydroid container setup + basic networking
- [ ] Basic window bridge (SurfaceControl → Wayland)
- [ ] Basic input bridge (keyboard/mouse)
- [ ] APK inspector integration (existing)

### Phase 2: Window Integration (Weeks 4-6)
- [ ] SurfaceControl ↔ Wayland foreign surface
- [ ] Per-app independent windows
- [ ] Window management (resize, move, minimize, close)
- [ ] Hyprland tiling/floating integration

### Phase 3: Input & Graphics (Weeks 7-9)
- [ ] Full input bridge (touch, gestures, IME)
- [ ] GPU acceleration (virtio-gpu, Venus, Vulkan)
- [ ] Graphics bridge (EGL/GLES/Vulkan)

### Phase 4: System Integration (Weeks 10-12)
- [ ] Clipboard bridge
- [ ] Notification bridge
- [ ] Audio bridge
- [ ] Package manager (APK install/remove)
- [ ] Notification bridge

### Phase 5: Polish & Testing (Weeks 13-15)
- [ ] Multiple apps simultaneously
- [ ] Hyprland tiling/floating
- [ ] Suspend/resume
- [ ] GPU acceleration verification
- [ ] Audio routing

---

## Technical Decisions & Rationale

### Why Waydroid + Custom Bridges (not pure ARCVM)?
| Factor | Waydroid + Bridges | Pure ARCVM |
|--------|-------------------|------------|
| Linux Kernel | Standard Linux kernel | Custom kernel |
| Maintenance | Lower (uses upstream) | Higher (custom kernel) |
| Hardware Support | Better (standard drivers) | Limited |
| GPU Acceleration | virtio-gpu/Virgl | Limited |
| Maintenance Burden | Lower | Higher |

### Android Version Target
- **Minimum**: Android 13 (API 33) - SurfaceControl stability
- **Target**: Android 14/15 (LineageOS 21+ base)
- **Architecture**: x86_64 + arm64-v8a (translation via libndk)

### Container Architecture
```
┌─────────────────────────────────────────────┐
│              Host (Mark Linux)              │
│  ┌─────────────────────────────────────────┐│
│  │         Waydroid LXC Container          ││
│  │  ┌────────────────────────────────────┐ ││
│  │  │      Android Userspace (AOSP)      │ ││
│  │  │  ┌────────────────────────────────┐ ││
│  │  │  │   Android Framework (SystemUI,  │ ││
│  │  │  │   Settings, Apps, etc.)        │ ││
│  │  │  └────────────────────────────────┘ ││
│  │  │  ┌────────────────────────────────┐ ││
│  │  │  │   MAI Bridges (Native Daemons) │ ││
│  │  │  │  - Window Bridge               │ ││
│  │  │  │  - Input Bridge                │ ││
│  │  │  │  - Graphics Bridge             │ ││
│  │  │  │  - etc.                        │ ││
│  │  │  └────────────────────────────────┘ ││
│  │  └────────────────────────────────────┘ ││
│  └─────────────────────────────────────────┘│
└─────────────────────────────────────────────┘
```

---

## Implementation Files Structure

```
android/
├── mai-core/                    # Core runtime & app lifecycle
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── app_lifecycle.rs
│   │   ├── app_state.rs
│   │   ├── ipc.rs
│   │   └── metadata.rs
│
├── mai-window-bridge/          # SurfaceControl ↔ Wayland
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── surface_control.rs
│   │   ├── wayland_foreign.rs
│   │   ├── surface_sync.rs
│   │   └── window_manager.rs
│
├── mai-input-bridge/           # Wayland ↔ Android input
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── input_translator.rs
│   │   ├── ime_handler.rs
│   │   └── gesture.rs
│
├── mai-window-bridge/          # SurfaceControl ↔ Wayland
│   ...
├── mai-graphics-bridge/
├── mai-clipboard-bridge/
├── mai-notification-bridge/
├── mai-audio-bridge/
├── mai-package-manager/
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── apk_installer.rs  (extends existing apk-installer)
│   │   ├── flatpak_backend.rs
│   │   └── aur_backend.rs
├── mai-security-manager/
├── mai-audio-bridge/
├── mai-notification-bridge/
├── mai-clipboard-bridge/
├── mai-android-platform/
│   ├── waydroid-config/
│   ├── container-setup.sh
│   ├── network-setup.sh
│   └── image-patches/
└── mai-core/
    ├── Cargo.toml
    ├── src/
    │   ├── lib.rs
    │   ├── app_lifecycle.rs
    │   ├── app_state.rs
    │   ├── ipc.rs
│   │   └── metadata.rs
```

---

## Next Steps

1. **Create Cargo workspace** for `android/` directory
2. **Implement MAI Core** - App lifecycle + IPC
3. **Implement Window Bridge** - SurfaceControl → Wayland foreign
3. **Extend APK installer** for package manager
4. **Build Waydroid container** with custom image
5. **Test window bridge** with simple Android app

---

## Dependencies to Add

```toml
# Common dependencies across MAI crates
[dependencies]
tokio = { version = "1", features = ["full"] }
tokio-stream = "0.1"
anyhow = "1"
thiserror = "1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tokio-util = { version = "0.7", features = ["codec"] }
tracing = { version = "0.1", features = ["std"] }
tracing-subscriber = { version = "0.3", features = ["env-filter"] }

# Wayland
wayland-client = { version = "0.30", features = ["client", "x11", "wayland"] }
wayland-protocols = "0.30"
wayland-backend = "0.30"
smithay-client-toolkit = "0.15"

# Android
android-system-properties = "0.2"
libc = "0.2"

# Graphics
ash = { version = "0.37", features = ["extensions", "v1_3"] }
gbm = "0.11"
drm = "0.1"
egl = "0.12"
gles = "0.12"

# Async
futures = "0.3"
async-trait = "0.1"

# Serialization
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

---

## Immediate Next Steps

1. **Create Cargo workspace** in `/mnt/h/LinuxOSbykrlmrk/android/`
2. **Implement MAI Core** - App lifecycle, state machine, IPC
3. **Implement Window Bridge** - SurfaceControl client + Wayland foreign registry
3. **Extend APK installer** for package manager integration
4. **Create Waydroid container config** with custom patches
5. **Build test ISO** with MAI components

---

## Success Criteria

| Milestone | Criteria |
|-----------|----------|
| **M1: Window Bridge** | Android app launches as independent Wayland window |
| **M2: Multiple Apps** | 3+ Android apps run simultaneously as independent windows |
| **M3: Input** | Keyboard, mouse, touch work in Android apps |
| **M4: GPU** | Hardware-accelerated rendering (Vulkan/OpenGL ES) |
| **M5: Full Integration** | Clipboard, notifications, audio, file sharing |
| **M6: Installer** | `mark-install` can install APKs from GUI |

---

**Next Action**: Create Cargo workspace and implement MAI Core with basic app lifecycle management.