# MAI M3.3 — DMA-BUF Interoperability Report

**Date:** 2026-11-18  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Component:** `mai-graphics-bridge`  
**Status:** IMPLEMENTED (backend), NOT VALIDATED (no hardware)

## 1. DMA-BUF Architecture

```
Android Container                      Linux Host (MAI)
┌─────────────────┐                    ┌──────────────────┐
│  App Surface    │  DMA-BUF fd        │  GraphicsBridge  │
│  (SurfaceFlinger│  ───────────────►  │  import_dmabuf() │
│   BufferQueue)  │                    │                  │
└─────────────────┘   lxc-attach       └──────────────────┘
                                                      │
                                                      ▼
                                              ┌──────────────┐
                                              │   GBM        │
                                              │  import_buf  │
                                              │  from_dmabuf │
                                              └──────────────┘
                                                      │
                                                      ▼
                                              ┌──────────────┐
                                              │   Wayland    │
                                              │  zwp_linux   │
                                              │  _dmabuf_v1  │
                                              └──────────────┘
                                                      │
                                                      ▼
                                              ┌──────────────┐
                                              │  Hyprland    │
                                              │  Compositor  │
                                              └──────────────┘
```

## 2. DMA-BUF File Descriptor Ownership

| FD | Creator | Owner | Lifecycle |
|----|---------|-------|-----------|
| DMA-BUF fd | Android kernel (via AHardwareBuffer) | `AndroidSurface` | Closed on `Drop` via `libc::close()` |
| DRM fd | `DrmGbmBackend::new()` | `DrmDeviceHandle` (OwnedFd) | Closed on `Drop` |
| GBM buffer fd | `gbm::Device::create_buffer_object()` | `BufferObject` (gbm crate) | Managed by gbm crate |
| SyncObj fd | DRM ioctl (borrowed from DRM fd) | `SyncObj` | Not closed (borrowed) |

## 3. FourCC Format Handling

The `DrmFormat` enum in `lib.rs` maps to DRM fourcc codes via `DrmGbmBackend::convert_format()`:

| MAI Format | DRM Fourcc | Notes |
|------------|-----------|-------|
| ARGB8888 | DRM_FORMAT_ARGB8888 | 32-bit RGBA |
| XRGB8888 | DRM_FORMAT_XRGB8888 | 32-bit RGB, no alpha |
| RGB888 | DRM_FORMAT_RGB888 | 24-bit RGB |
| RGB565 | DRM_FORMAT_RGB565 | 16-bit RGB |
| RGBA8888 | DRM_FORMAT_ABGR8888 | Close match (byte order) |
| BGRA8888 | DRM_FORMAT_BGRA8888 | 32-bit BGRA |
| YUYV | DRM_FORMAT_YUYV | YUV 4:2:2 packed |
| NV12 | DRM_FORMAT_NV12 | YUV 4:2:0 planar |
| NV21 | DRM_FORMAT_NV21 | YUV 4:2:0 planar (swapped) |
| P010 | DRM_FORMAT_P010 | 10-bit YUV 4:2:0 |
| YUV420 | DRM_FORMAT_YUV420 | YUV 4:2:0 |
| YUV422 | DRM_FORMAT_YUV422 | YUV 4:2:2 |
| R8 | DRM_FORMAT_R8 | 8-bit single channel |
| R16 | DRM_FORMAT_R16 | 16-bit single channel |
| RG88 | DRM_FORMAT_GR88 | Close match |
| RG1616 | DRM_FORMAT_GR1616 | 16-bit two channels |

## 4. Modifier Handling

DRM format modifiers are passed through the DMA-BUF import path:

```rust
// In backend.rs::import_dmabuf()
gbm::Modifier::from(modifier)
```

Modifier values:
- `0` = `DRM_FORMAT_MOD_LINEAR` (linear layout)
- `1` = `DRM_FORMAT_MOD_INVALID` (implicit, rejected by validation)
- Vendor-specific modifiers (NVIDIA, AMD, Intel, etc.)

**Validation:** `validate_dmabuf_params()` rejects `u64::MAX` (`DRM_FORMAT_MOD_INVALID`) as invalid.

## 5. Plane Metadata

For multi-planar formats (NV12, NV21, P010, YUV420, YUV422):

```rust
pub struct PlaneInfo {
    pub fd: i32,      // DMA-BUF file descriptor for this plane
    pub offset: u64,  // Byte offset within the fd
    pub stride: u32,  // Bytes per row for this plane
}
```

The `BufferHandle` contains a `Vec<PlaneInfo>` for multi-planar support. Currently single-plane (plane_idx=0) for all formats; multi-plane support can be extended when needed.

## 6. Stride and Offset Validation

Stride validation in `validate_dmabuf_params()`:
- Single-plane formats: stride >= width * bytes_per_pixel (heuristic)
- Multi-plane formats: stride validation deferred to GBM import
- Offset: must be >= 0 (validated by GBM import)

**Note:** Full stride/offset validation requires the actual DMA-BUF fd metadata, which can be queried via `DRM_IOCTL_MODE_ADDFB2` or `dma_heap` ioctls. Currently relying on GBM import validation.

## 7. Import Capability Verification

DMA-BUF import capability is detected via `graphics_capabilities.rs`:

- `has_prime`: DRM_PRIME capability (required for DMA-BUF sharing)
- `has_dumb_buffer`: DRM dumb buffer capability
- GBM device presence indicates import/export support

The `GraphicsCapabilitiesDetector::detect_dmabuf_caps()` returns:
- `import: true` if GBM device is available
- `export: true` if GBM device is available
- `max_fds: 4` (typical multi-plane limit)

## 8. Synchronization (Fence Ownership)

### 8.1 SyncFd (Linux sync_file)

Wraps a sync_file fd with RAII semantics:

```rust
pub struct SyncFd {
    fd: OwnedFd,
}

impl SyncFd {
    pub fn from_raw_fd(fd: RawFd) -> Result<Self, GraphicsBridgeError>
    pub fn wait_timeout(&self, timeout: Duration) -> Result<bool, GraphicsBridgeError>
    pub fn wait(&self) -> Result<bool, GraphicsBridgeError>
    pub fn is_signaled(&self) -> Result<bool, GraphicsBridgeError>
}
```

Uses `libc::poll()` on the sync_file fd. fd closed on `Drop`.

### 8.2 SyncObj (DRM Syncobj)

GPU↔GPU synchronization via DRM syncobj ioctls:

```rust
pub struct SyncObj {
    fd: RawFd,      // Borrowed from DRM device (not owned)
    handle: u32,
}

impl SyncObj {
    pub fn create(drm_fd: RawFd) -> Result<Self, GraphicsBridgeError>
    pub fn wait_timeout(&mut self, timeout: Duration) -> Result<bool, GraphicsBridgeError>
    pub fn signal(&mut self) -> Result<(), GraphicsBridgeError>
    pub fn reset(&mut self) -> Result<(), GraphicsBridgeError>
}
```

Ioctls used:
- `DRM_IOCTL_SYNCOBJ_CREATE` (0x400474d8)
- `DRM_IOCTL_SYNCOBJ_DESTROY` (0x400474d9)
- `DRM_IOCTL_SYNCOBJ_WAIT` (0xc00874da)
- `DRM_IOCTL_SYNCOBJ_SIGNAL` (0xc00874db)
- `DRM_IOCTL_SYNCOBJ_RESET` (0xc00874dc)
- `DRM_IOCTL_SYNCOBJ_IMPORT_SYNC_FILE` (0xc00874dd)
- `DRM_IOCTL_SYNCOBJ_EXPORT_SYNC_FILE` (0xc00874de)

### 8.3 Fence Lifecycle

```
Android App GPU                    Linux Host GPU
     │                                │
     ▼                                ▼
  Render                              Wait
     │                                │
     ▼ (fence signaled)               ▼
  Export sync_file fd ─────────────► Import sync_file fd
     │                                │
     ▼                                ▼
  DMA-BUF fd + fence              Wayland buffer attach
     │                                │
     ▼                                ▼
  lxc-attach ─────────────────────► Display
```

## 9. Error Handling and Cleanup

All DMA-BUF operations return `GraphicsBridgeError`:

| Error | Condition |
|-------|-----------|
| `DmabufImportFailed` | GBM import fails, invalid fd, invalid modifier |
| `FormatNotSupported` | Format not in `convert_format()` match |
| `ConfigError` | Missing GBM device, invalid dimensions |
| `IpcError(std::io::Error)` | ioctl failure, poll failure |

Cleanup on error:
- DMA-BUF fd: Closed when `AndroidSurface` is dropped
- GBM buffer: Managed by gbm crate's `BufferObject` Drop
- SyncObj: Destroyed via `DRM_IOCTL_SYNCOBJ_DESTROY` in `Drop`
- SyncFd: Closed via `nix::unistd::close()` in `Drop`

## 10. Zero-Copy Claim

**Zero-copy is achieved** when:
1. Android app renders to AHardwareBuffer backed by DMA-BUF
2. DMA-BUF fd is passed to Linux host (no pixel copy)
3. Linux GBM imports the DMA-BUF fd (no pixel copy, just metadata)
4. Wayland compositor receives `wl_buffer` from DMA-BUF (no pixel copy)
5. Compositor displays the buffer directly

**Not zero-copy when:**
- Format conversion is needed (e.g., RGBA→BGRA)
- Modifier mismatch requires buffer copy
- CPU readback is needed for any reason

## 11. Files

| File | Purpose |
|------|---------|
| `android/mai-graphics-bridge/src/backend.rs` | DMA-BUF import/export, validation |
| `android/mai-graphics-bridge/src/buffer_sync.rs` | SyncFd, SyncObj, fence primitives |
| `android/mai-graphics-bridge/src/graphics_capabilities.rs` | DMA-BUF capability detection |
| `android/mai-graphics-bridge/src/android_surface.rs` | AndroidSurface DMA-BUF wrapper |
