# MAI M3.6 — Phase 5: NVIDIA Compatibility

**Date:** 2026-11-20  
**Component:** `mai-graphics-bridge/src/graphics_capabilities.rs`, `drm.rs`, `backend.rs`  
**Host GPU:** NVIDIA GeForce RTX 2060 SUPER, 8192 MiB  
**Environment:** WSL2 (`6.18.54.1-microsoft-standard-WSL2`), Arch Linux

---

## 1. Status

| Capability | Status | Evidence |
|------------|--------|----------|
| Detect NVIDIA DRM driver name | **IMPLEMENTED / UNIT TESTED** | `DrmCaps::driver_is_nvidia`, `drm_caps_detects_nvidia_driver_name` |
| Query DRM driver via `DRM_IOCTL_VERSION` | **IMPLEMENTED** | `query_driver_info`; reports `faux_driver` here |
| Report NVIDIA support honestly when absent | **IMPLEMENTED** | capabilities carry the real driver name, no hardcoded success |
| NVIDIA DRM render node in this environment | **NOT PRESENT** | `/dev/dri/renderD128` → `faux_driver` |
| GBM/DMA-BUF allocation on NVIDIA | **BLOCKED** | no `nvidia-drm` node; allocation fails explicitly |
| NVIDIA + Wayland `linux-dmabuf` presentation | **BLOCKED** | no reachable `zwp_linux_dmabuf_v1`; no NVIDIA DRM node |
| NVIDIA hardware validation | **NOT PERFORMED** | WSL2 only |

**NVIDIA path: NOT VALIDATED.**

---

## 2. What the Environment Actually Exposes

### 2.1 User-space NVIDIA stack is visible

```text
$ nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv,noheader
NVIDIA GeForce RTX 2060 SUPER, 621.14, 8192 MiB

$ nvidia-smi -L
GPU 0: NVIDIA GeForce RTX 2060 SUPER (UUID: GPU-f46a3e94-d6a3-70db-34c9-6edbc5d4329e)

$ ls /usr/lib/wsl/lib | head
libcuda.so
libcuda.so.1
libcudadebugger.so.1
libd3d12.so
libd3d12core.so
libdxcore.so
libnvcuvid.so
...
```

This is WSL’s user-space CUDA/D3D12 translation stack. It is **not** a Linux
DRM/KMS driver.

### 2.2 No NVIDIA DRM device

```text
$ ls -l /dev/dri
crw------- 1 root root 226,   0 ... card0
crw------- 1 root root 226, 128 ... renderD128

$ readlink -f /sys/class/drm/renderD128/device/driver
/sys/bus/faux/drivers/faux_driver

$ cat /sys/class/drm/renderD128/device/uevent
DRIVER=faux_driver
```

- `/dev/nvidia*` does not exist.
- `/proc/driver/nvidia/version` does not exist.
- No `nvidia` / `nvidia-drm` module is loaded.
- The only GPU interface is `/dev/dxg` (`dxgkrnl`), WSL’s paravirtual GPU
  transport, which does not expose a Linux DRM render node with DMA-BUF export.

Consequences:

- `drm.rs` ioctls may succeed against `faux_driver` but describe a fake device;
  `DrmCaps.driver_name` correctly reports `faux_driver` and
  `driver_is_nvidia()` is `false`.
- GBM allocation on `renderD128` is not a real scanout/render allocation and is
  not treated as evidence of NVIDIA support.
- There is no NVIDIA DMA-BUF exporter to import into a compositor.

### 2.3 Compositor capability

Live WSLg probe:

```text
connected=true
globals=21
has_compositor=true
compositor_version=4
has_linux_dmabuf=false
dmabuf_format_count=0
```

WSLg’s Weston does not advertise `zwp_linux_dmabuf_v1`, so even a valid NVIDIA
DMA-BUF could not be attached here.

## 3. Code-Level NVIDIA Handling

`DrmCaps`:

```rust
pub struct DrmCaps {
    pub available: bool,
    pub driver_name: String,
    pub driver_version: String,
    ...
}

impl DrmCaps {
    pub fn driver_is_nvidia(&self) -> bool {
        self.driver_name.to_ascii_lowercase().contains("nvidia")
    }
}
```

- Driver name/version come from a real `DRM_IOCTL_VERSION` ioctl.
- `DRM_IOCTL_GET_CAP` uses the correct `struct drm_get_cap` layout and request
  number (`0xc010641c`); unsupported capabilities are reported as zero/false,
  not fabricated.
- No code path asserts “NVIDIA works” based on `nvidia-smi` alone.

## 4. Why WSL2 Cannot Validate the NVIDIA Path

The MAI presentation path requires all of:

1. a DRM render node owned by the NVIDIA driver;
2. GBM or equivalent allocation with `DMA_BUF` export;
3. a compositor that imports `zwp_linux_dmabuf_v1` buffers;
4. an Android producer whose buffer can be exported as DMA-BUF.

WSL2 provides (1) only as `faux_driver`, (2) not for `nvidia-drm`, (3) not in
WSLg Weston, and (4) not without Waydroid/agent. Any claim of NVIDIA
compatibility from this environment would be false.

## 5. Exact Prerequisites for NVIDIA Validation

| Requirement | Detail |
|-------------|--------|
| Host OS | Bare-metal Linux (not WSL2) |
| Driver | Proprietary NVIDIA driver with `nvidia-drm` (e.g. 550+ series) |
| Kernel parameter | `nvidia-drm.modeset=1` |
| Device nodes | `/dev/dri/card*` and `/dev/dri/renderD128` owned by `nvidia-drm`; `/dev/nvidia*` present |
| Verification | `readlink -f /sys/class/drm/renderD128/device/driver` contains `nvidia-drm`; `nvidia-smi` works |
| Compositor | Hyprland (or another `linux-dmabuf` v3 compositor) on that GPU |
| Buffer path | GBM allocation with `DMA_BUF` export, or Android producer exporting via the agent |
| Android | Waydroid/LXC with the Phase 4 agent |
| Test | Probe reports `has_linux_dmabuf=true` and formats; then present real frames and verify on-screen output |

Additionally, hybrid-GPU laptops must force the compositor and the producer onto
the NVIDIA render node (`DRI_PRIME`, `__NV_PRIME_RENDER_OFFLOAD`, or an explicit
device selection); otherwise buffers may be allocated on the iGPU and imported
cross-device, which is a separate validation case.

## 6. Test Evidence

| Test | Result |
|------|--------|
| `drm_caps_detects_nvidia_driver_name` | `nvidia-drm` → true; `amdgpu`/unknown → false |
| Live `DRM_IOCTL_VERSION` | returns `faux_driver` (honest, not NVIDIA) |
| `nvidia-smi` query | RTX 2060 SUPER / 621.14 (user-space only) |
| DRM node ownership | `faux_driver` |
| `zwp_linux_dmabuf_v1` | absent |
| Real NVIDIA frame presentation | **NOT PERFORMED** |

---

*Phase 5 result: NVIDIA detection and honest reporting are implemented and unit
tested. The environment exposes only WSL’s translation stack and a `faux_driver`
DRM node, so NVIDIA DMA-BUF/Wayland compatibility remains **NOT VALIDATED**.*
