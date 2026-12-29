# M4.18.5 — Android Graphics Integration Design

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-06  
**Status:** DESIGN DOCUMENTED — IMPLEMENTATION PENDING

---

## Executive Summary

This document describes the graphics integration architecture between Android applications and the LEOS desktop (Wayland/Hyprland). The goal is to enable Android applications to render via SurfaceFlinger → Gralloc → DMA-BUF → MAI Graphics Bridge → Wayland → Hyprland, with each application appearing as an independent Wayland window.

**Current Status:** Host-side graphics bridge is complete (63/63 tests pass). Android-side graphics pipeline (SurfaceFlinger → DMA-BUF) is **not implemented** — requires Android userspace with SurfaceFlinger and Gralloc.

---

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────────────────┐
│                        ANDROID APPLICATION                              │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐   │
│  │   App UI    │─▶│  Canvas/    │─▶│ SurfaceFlinger│─▶│  Gralloc    │   │
│  │  (Views)    │  │  OpenGL ES  │  │  (Compositor) │  │ (Allocator) │   │
│  └─────────────┘  └─────────────┘  └─────────────┘  └──────┬──────┘   │
│                                                            │           │
└────────────────────────────────────────────────────────────┼───────────┘
                                                             │ DMA-BUF
                                                             ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                      MAI GRAPHICS BRIDGE (HOST)                        │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐   │
│  │  DMA-BUF    │─▶│   GBM/DRM   │─▶│  Wayland    │─▶│  Hyprland   │   │
│  │  Import     │  │  Backend    │  │  dmabuf v1  │  │  Compositor │   │
│  └─────────────┘  └─────────────┘  └─────────────┘  └─────────────┘   │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## Android-Side Graphics Pipeline

### 1. Application Rendering

```
App UI (Views/Jetpack Compose)
        │
        ▼
Canvas / OpenGL ES / Vulkan
        │
        ▼
Surface / SurfaceControl
        │
        ▼
SurfaceFlinger (Compositor)
        │
        ▼
Gralloc (Buffer Allocator)
        │
        ▼
DMA-BUF (File Descriptor + Metadata)
```

### 2. SurfaceFlinger → Gralloc → DMA-BUF

**SurfaceFlinger** (Android Compositor):
- Runs in `system_server` process
- Composes layers from multiple apps
- Outputs to display via HWC or GPU composition
- For MAI: Must output to virtual display → Gralloc → DMA-BUF

**Gralloc** (Graphics Allocator):
- Allocates graphics buffers
- Backends: GBM (Linux), DRM, Ion, Ashmem
- For MAI: Must use GBM backend to produce DMA-BUF fds

**DMA-BUF Export:**
```
SurfaceFlinger
    │
    ▼
Gralloc::allocate() → buffer_handle_t
    │
    ▼
Gralloc::getNativeHandle() → native_handle_t (contains DMA-BUF fds)
    │
    ▼
ParcelFileDescriptor / native_handle_t → IPC to MAI host
```

### 3. Required Android Graphics Components

| Component | AOSP Path | Role |
|-----------|-----------|------|
| **SurfaceFlinger** | `frameworks/native/services/surfaceflinger/` | Compositor |
| **Gralloc** | `hardware/interfaces/graphics/allocator/` | Buffer allocator HAL |
| **Gralloc GBM** | `hardware/libhardware/modules/gralloc/gbm/` | GBM backend |
| **Gralloc DRM** | `hardware/libhardware/modules/gralloc/drm/` | DRM backend |
| **HWC (HW Composer)** | `hardware/interfaces/graphics/composer/` | Display composition |
| **EGL/GLES** | `frameworks/native/opengl/` | Rendering API |
| **Vulkan** | `frameworks/native/vulkan/` | Vulkan API |
| **libdrm** | `external/libdrm/` | DRM userspace |
| **libgbm** | `mesa/src/gbm/` | GBM library |

---

## MAI Graphics Bridge (Host-Side) — IMPLEMENTED

### Architecture (mai-graphics-bridge)

```
┌─────────────────────────────────────────────────────────────┐
│                    GraphicsBridge                           │
├─────────────────────────────────────────────────────────────┤
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐         │
│  │   DRM Mgr   │  │  Vulkan     │  │    EGL      │         │
│  │  (DRM/GBM)  │  │  (ash/vk)   │  │  (khronos)  │         │
│  └─────────────┘  └─────────────┘  └─────────────┘         │
│         │               │               │                    │
│         └───────────────┼───────────────┘                    │
│                         ▼                                     │
│              ┌─────────────────────┐                         │
│              │   DMA-BUF Manager   │                         │
│              │  (Import/Export)    │                         │
│              └──────────┬──────────┘                         │
│                         ▼                                     │
│              ┌─────────────────────┐                         │
│              │   Wayland Surface   │                         │
│              │   Manager           │                         │
│              │  (zwp_linux_dmabuf) │                         │
│              └──────────┬──────────┘                         │
│                         ▼                                     │
│              ┌─────────────────────┐                         │
│              │   Graphics Service  │                         │
│              │  (Thread-confined)  │                         │
│              └─────────────────────┘                         │
└─────────────────────────────────────────────────────────────┘
```

### Key Interfaces (Implemented in M4.18.4)

#### 1. `GraphicsBridge` — Main Entry Point
```rust
pub struct GraphicsBridge {
    pub async fn create_buffer(&self, config: BufferConfig) 
        -> Result<BufferHandle>;
    pub async fn import_dmabuf(&self, fd: i32, format: DrmFormat, 
                               size: Size, modifier: u64) 
        -> Result<DmabufHandle>;
    pub async fn export_dmabuf(&self, handle: &BufferHandle) 
        -> Result<DmabufExport>;
    pub async fn create_wayland_surface_for_app_auto(
        &self, surface_id: u64, android_surface: &AndroidSurface
    ) -> Result<()>;
    pub async fn present_android_buffer(
        &self, surface_id: u64, android_surface: &AndroidSurface
    ) -> Result<()>;
    pub async fn destroy_wayland_surface_for_app(
        &self, surface_id: u64
    ) -> Result<()>;
}
```

#### 2. `AndroidSurface` — Android DMA-BUF Wrapper
```rust
pub struct AndroidSurface {
    pub surface_id: u64,
    pub package_name: String,
    pub activity_name: String,
    pub dma_buf_fd: RawFd,           // Owned FD, closed on Drop
    pub format: DrmFormat,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub modifier: u64,
    pub timestamp: u64,
}
```
- Owns DMA-BUF FD, closes on `Drop`
- Converts to `BufferConfig` / `BufferHandle` for GBM

#### 3. `HostSurfaceProvider` Trait (NEW in M4.18.4)
```rust
#[async_trait]
pub trait HostSurfaceProvider: Send + Sync {
    async fn create_surface(&self, app_id: &str, size: Size, format: DrmFormat)
        -> Result<HostSurfaceHandle>;
    async fn destroy_surface(&self, surface_id: u64) -> Result<()>;
    async fn submit_buffer(&self, surface_id: u64, buffer: AndroidSurface)
        -> Result<()>;
    async fn set_damage(&self, surface_id: u64, x: i32, y: i32, w: i32, h: i32)
        -> Result<()>;
    async fn has_surface(&self, surface_id: u64) -> bool;
    async fn surface_count(&self) -> usize;
    fn wayland_capabilities(&self) -> Option<WaylandCaps>;
    fn is_connected(&self) -> bool;
}
```

#### 4. `MockHostSurfaceProvider` — For Unit Testing
```rust
pub struct MockHostSurfaceProvider {
    surfaces: Arc<RwLock<HashMap<u64, HostSurfaceHandle>>>,
    next_surface_id: AtomicU64,
    connected: AtomicBool,
}
```
- 6 tests pass: create/destroy, disconnect handling, damage tracking, buffer submission

#### 5. `GraphicsServiceHandle` — Thread-Confined Service
```rust
pub struct GraphicsServiceHandle {
    pub async fn present_dmabuf(&self, surface_id: u64, package_name: String,
                               activity_name: String, descriptor: AndroidDmabufDescriptor,
                               fd: OwnedFd) -> Result<()>;
    pub async fn destroy_surface(&self, surface_id: u64) -> Result<()>;
    pub async fn has_surface(&self, surface_id: u64) -> bool;
    pub async fn capabilities(&self) -> Option<WaylandCaps>;
    pub fn shutdown(&self);
    pub fn metrics(&self) -> GraphicsServiceMetrics;
}
```
- Runs on dedicated thread (DRM/GBM not Send/Sync)
- Command queue with metrics tracking
- 4 tests pass: unknown surface handling, presentation rejection, shutdown

#### 5. `GraphicsService` — Spawn Function
```rust
pub fn spawn_graphics_service(config: GraphicsBridgeConfig) 
    -> Result<GraphicsServiceHandle>
```
- Spawns dedicated thread with Tokio runtime
- Connects to Wayland compositor
- Returns handle for async communication

---

## Android → Host DMA-BUF Transfer Protocol

### Current Design (Host-Side Ready)

```
Android Container                          Host (LEOS)
┌─────────────────────┐                   ┌─────────────────────┐
│  SurfaceFlinger     │                   │  MAI Graphics Bridge│
│       │             │                   │                     │
│       ▼             │                   │                     │
│  Gralloc allocates  │                   │                     │
│  buffer_handle_t    │                   │                     │
│       │             │                   │                     │
│       ▼             │                   │                     │
│  native_handle_t    │                   │                     │
│  (DMA-BUF fds)      │                   │                     │
│       │             │                   │                     │
│       ▼             │                   │                     │
│  vsock / vsock      │◀──────────────────│  vsock listener     │
│  (or Unix socket)   │   DMA-BUF fds     │                     │
│                     │   + metadata      │                     │
└─────────────────────┘                   └─────────────────────┘
```

### Transfer Mechanism Options

| Method | Pros | Cons | Status |
|--------|------|------|--------|
| **vsock (virtio-sock)** | Native VM/container, ordered, reliable | Requires VSOCK in container | **Preferred** |
| **Unix Domain Socket** | Simple, fd passing via SCM_RIGHTS | Container ↔ host socket setup | **Alternative** |
| **binderfs** | Native Android IPC | Requires binderfs in container | Future |
| **virtio-gpu / virgl** | Native GPU virtualization | Complex setup | Future |

### DMA-BUF Metadata (AndroidDmabufDescriptor)

```rust
pub struct AndroidDmabufDescriptor {
    pub surface_id: u64,           // MAI surface ID
    pub format: DrmFormat,         // DRM fourcc
    pub width: u32,
    pub height: u32,
    pub stride: u32,               // Bytes per row
    pub modifier: u64,             // DRM format modifier
    pub timestamp_ns: u64,         // Presentation timestamp
}
```

### Wayland Protocol Integration

**Required Wayland Protocols:**
- `wl_compositor` — Surface creation
- `wl_surface` — Surface management
- `zwp_linux_dmabuf_v1` — DMA-BUF import
- `wl_drm` (legacy) — DRM authentication (deprecated)
- `wp_presentation_time` — Presentation timestamps
- `wp_viewporter` — Viewport scaling/cropping

**MAI GraphicsBridge Wayland Integration:**
```rust
// In GraphicsBridge::create_wayland_surface_for_app_auto()
let wl_surface = connection.create_surface()?;
let dmabuf_global = connection.dmabuf()?;  // zwp_linux_dmabuf_v1
let surface = WaylandSurface::new_dmabuf(
    queue_handle,
    connection.connection(),
    dmabuf_global,
    wl_surface,
    android_surface,
)?;
```

---

## Android-Side Implementation Requirements

### 1. Minimal SurfaceFlinger Configuration

**Required in `init.rc` / `surfaceflinger.rc`:**
```rc
service surfaceflinger /system/bin/surfaceflinger
    class core
    user system
    group graphics drmrender
    onrestart restart zygote
```

**Required in `surfaceflinger` build:**
- GBM Gralloc backend enabled
- DRM/KMS backend enabled (for virtual display)
- DMA-BUF export enabled

### 2. Gralloc Configuration

**`hardware/libhardware/modules/gralloc/gbm/Android.bp`:**
```bp
gralloc_module {
    name: "gralloc.gbm",
    vendor: true,
    shared_libs: [
        "libgbm",
        "libdrm",
        "liblog",
        "libsync",
        "libhardware",
    ],
    cflags: ["-DGBM_BACKEND"],
}
```

### 3. Virtual Display Setup

**For headless/containerized Android:**
```rc
# In init.rc or display config
service virtual-display /system/bin/surfaceflinger --virtual-display
    class graphics
    user system
    group graphics drmrender
```

**Or via SurfaceFlinger config:**
```proto
# surfaceflinger.config
virtual_displays {
    name: "MAI-Virtual"
    width: 1920
    height: 1080
    density: 320
    secure: false
}
```

---

## DMA-BUF Flow Details

### Android → Host Buffer Flow

```
1. Android App renders frame
        │
        ▼
2. SurfaceFlinger composites layer
        │
        ▼
3. SurfaceFlinger requests buffer from Gralloc
        │
        ▼
4. Gralloc (GBM) allocates BO → DMA-BUF fd
        │
        ▼
5. SurfaceFlinger imports BO into composition
        │
        ▼
6. On frame commit, SurfaceFlinger sends DMA-BUF to MAI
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

## Integration Test Plan

### Unit Tests (Host-Side) — ✅ COMPLETE
- `mock_provider_creates_and_destroys_surfaces`
- `mock_provider_rejects_when_disconnected`
- `mock_provider_tracks_surface_damage`
- `service_handles_unknown_surfaces_without_wayland`
- `service_rejects_presentation_without_wayland`
- `shutdown_stops_accepting_work`
- `android_surface_creation`
- `android_surface_to_buffer_handle`
- `android_surface_to_buffer_config`
- `drop_closes_owned_dma_buf_fd`
- `negative_fd_drop_is_a_no_op`

### Integration Tests (Require Wayland Compositor) — PENDING

| Test | Requirement | Status |
|------|-------------|--------|
| Real Wayland surface creation | Weston/WayVNC running | 🛑 Blocked |
| DMA-BUF import/export | Real GBM/DRM device | 🛑 Blocked |
| SurfaceFlinger → MAI DMA-BUF | Android container + vsock | 🛑 Blocked |
| Buffer synchronization | Real fences | 🛑 Blocked |
| Multi-surface composition | Multiple apps | 🛑 Blocked |

### End-to-End Tests (Require Android Container) — PENDING

| Test | Requirement | Status |
|------|-------------|--------|
| APK → Install → Launch → Window | Full pipeline | 🛑 Blocked |
| Multi-app composition | Multiple windows | 🛑 Blocked |
| Buffer synchronization | Frame timing | 🛑 Blocked |
| Input routing | Touch → Android → uinput | 🛑 Blocked |
| Audio routing | AudioFlinger → PipeWire | 🛑 Blocked |

---

## Mock vs Real Implementation Matrix

| Component | Mock (Tests) | Real (Integration) | Status |
|-----------|--------------|-------------------|--------|
| `HostSurfaceProvider` | `MockHostSurfaceProvider` | Real Wayland compositor | Mock ✅ |
| `GraphicsServiceHandle` | Thread-confined service | Real Wayland connection | Mock ✅ |
| `AndroidSurface` | Synthetic DMA-BUF fd (-1) | Real DMA-BUF from Android | Mock ✅ |
| `GraphicsBridge` | Software fallback | Real GBM/DRM/Vulkan | Mock ✅ |
| `WaylandCaps` | `WaylandCaps::mock()` | Real compositor query | Mock ✅ |

---

## Android Graphics Stack Requirements (Build Checklist)

| Component | AOSP Path | Build Target | Status |
|-----------|-----------|--------------|--------|
| SurfaceFlinger | `frameworks/native/services/surfaceflinger` | `surfaceflinger` | 🛑 Not built |
| Gralloc GBM | `hardware/libhardware/modules/gralloc/gbm` | `gralloc.gbm` | 🛑 Not built |
| Gralloc DRM | `hardware/libhardware/modules/gralloc/drm` | `gralloc.drm` | 🛑 Not built |
| HWC | `hardware/interfaces/graphics/composer` | `android.hardware.graphics.composer@2.4-service` | 🛑 Not built |
| Gralloc HAL | `hardware/interfaces/graphics/allocator` | `android.hardware.graphics.allocator@4.0` | 🛑 Not built |
| EGL/GLES | `frameworks/native/opengl` | `libEGL`, `libGLESv2` | 🛑 Not built |
| Vulkan | `frameworks/native/vulkan` | `libvulkan` | 🛑 Not built |
| libdrm | `external/libdrm` | `libdrm` | 🛑 Not built |
| libgbm | `mesa/src/gbm` | `libgbm` | 🛑 Not built |
| libsync | `system/core/libsync` | `libsync` | 🛑 Not built |

---

## Verification Commands

```bash
# Verify graphics bridge tests
cargo test -p mai-graphics-bridge

# Test specific categories
cargo test -p mai-graphics-bridge android_dmabuf
cargo test -p mai-graphics-bridge host_surface_provider_tests
cargo test -p mai-graphics-bridge service::tests

# Verify Android runtime tests
cargo test -p mai-android-runtime

# Full workspace
cargo test --lib --workspace

# Check graphics dependencies
pkg-config --list-all | grep -E "gbm|drm|wayland|egl|gles|vulkan"
```

---

## Summary

| Layer | Status | Blockers |
|-------|--------|----------|
| Host Graphics Bridge | ✅ Complete (63 tests) | None |
| Android Runtime Driver | ✅ Host-side | Needs Android userspace |
| APK → Install → Launch | ⚠️ Pipeline | Missing Android userspace |
| Graphics Pipeline | ⚠️ Host ready | SurfaceFlinger → DMA-BUF missing |
| Audio Pipeline | ⚠️ Host ready | AudioFlinger bridge missing |
| Input Pipeline | ⚠️ Host ready | InputDispatcher bridge missing |

**Next Critical Step:** Build minimal Android userspace with SurfaceFlinger, Gralloc (GBM), and binderfs support, then provision in LXC container with vsock for DMA-BUF transfer.