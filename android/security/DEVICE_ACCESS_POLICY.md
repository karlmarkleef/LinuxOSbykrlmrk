# M4.18.9F — Device Access Policy

**Status:** PROPOSAL — defines the target device access model for the
marklinux-android container. Implementation requires M4.18.9F.2 and F.3
authorization.

---

## 1. BinderFS (M4.18.9F.2)

### Requirement
Android IPC requires Binder. The container must have access to Binder devices.

### Architecture Decision
**Per-container BinderFS instance** (not bind-mount from host).

Rationale:
- Each container gets an isolated Binder context.
- No cross-container Binder IPC is possible.
- The container can allocate its own devices via `binder-control`.
- Matches the 9E verification: "BinderFS in a new IPC namespace" PASS.

### Implementation

Inside the container's mount namespace:
```
mount -t binder binder /dev/binderfs
```

LXC config entry:
```
lxc.mount.entry = binderfs dev/binderfs binder defaults 0 0
```

The container's init process (or a startup script) must:
1. Mount binderfs at `/dev/binderfs`
2. Use `binder-control` to allocate devices if needed
3. Set appropriate permissions on `/dev/binderfs/binder`

### Security Constraints
- The container must NOT have access to the host's binderfs.
- `binder-control` access is restricted to the container's init (UID 0 inside container).
- No other process outside the container can access these devices.

### Verification
```bash
# Inside container:
ls /dev/binderfs/
# Expected: binder binder-control features [hwbinder vndbinder if configured]

# Test BINDER_VERSION:
python3 -c "
import fcntl, struct, os
fd = os.open('/dev/binderfs/binder', os.O_RDWR)
buf = struct.pack('i', 0)
result = fcntl.ioctl(fd, 0xc0046209, buf)  # BINDER_VERSION
print(f'Protocol: {struct.unpack(\"i\", result)[0]}')
os.close(fd)
"
```

---

## 2. DRM / GPU (M4.18.9F.3)

### Requirement
Android graphics rendering requires GPU access via DRM.

### Target Hardware
- NVIDIA RTX 2060 SUPER (primary)
- VMware SVGA (vmwgfx) for VM testing

### Device Nodes
```
/dev/dri/card0      — DRM master device
/dev/dri/renderD128 — render node (no DRM master needed)
```

### Access Model
- Container gets bind-mount of `/dev/dri`
- Container processes access via render node (renderD128)
- DRM master access is NOT given to the container (host compositor owns master)
- Android's HWComposer/SurfaceFlinger uses the render node for buffer allocation

### LXC Config
```
lxc.mount.entry = /dev/dri dev/dri none bind,optional 0 0
```

### Cgroup Device Rules (cgroup v2)
On cgroup v2, device access is controlled via eBPF programs attached to the
cgroup, not `lxc.cgroup.devices.allow` (which is cgroup v1 only).

For LXC 6.x on cgroup v2, device access is managed through:
- The `lxc.mount.entry` bind-mount (filesystem-level access)
- File permissions on the device nodes
- Optionally: `lxc.cgroup2.devices.allow` if LXC supports the v2 device controller

### Security Constraints
- Container gets render node access ONLY (not card0 master).
- No `CAP_SYS_RAWIO` (prevents direct port I/O).
- No `CAP_SYS_ADMIN` for DRM ioctls that require master.

### Verification
```bash
# Inside container:
ls -la /dev/dri/
# Expected: card0, renderD128

# Test render node access:
python3 -c "
import os
fd = os.open('/dev/dri/renderD128', os.O_RDWR)
print(f'Render node opened: fd={fd}')
os.close(fd)
"
```

---

## 3. Wayland Socket (M4.18.9F.3)

### Requirement
Android apps must present their surfaces to the LEOS Wayland compositor
(Hyprland). Each app gets its own window.

### Architecture
```
Android app → SurfaceFlinger → hwcomposer → Wayland client
    → LEOS Wayland socket → Hyprland → display
```

### Socket Path
Hyprland exposes the Wayland socket at:
```
$XDG_RUNTIME_DIR/wayland-0
```

Typically: `/run/user/<uid>/wayland-0`

For the LEOS user (karlmark1337, UID 1000):
```
/run/user/1000/wayland-0
```

### Container Access
The socket must be mounted into the container:
```
lxc.mount.entry = /run/user/1000/wayland-0 run/wayland-0 none bind,optional 0 0
```

Inside the container, set:
```
export WAYLAND_DISPLAY=wayland-0
export XDG_RUNTIME_DIR=/run
```

### Security Constraints
- Socket access is read/write for the container user only.
- The container cannot create new Wayland sockets.
- No access to other users' sockets.
- The host compositor authenticates clients via `SO_PEERCRED` — the container's
  mapped UID must be authorized by the compositor.

### Per-App Window Model
Each Android app's Activity renders to its own Wayland surface:
1. MAI graphics bridge creates a `wl_surface` per app.
2. Android's buffer (DMA-BUF) is attached to that surface.
3. Hyprland displays it as an independent window.
4. Window lifecycle (create/destroy/focus) is managed by MAI window bridge.

This is NOT a single Android desktop window. Each app is independent.

---

## 4. Device Access Summary Matrix

| Device | Container Access | Security Level | Phase |
|--------|-----------------|----------------|-------|
| `/dev/binderfs/*` | Own instance (mount) | Isolated per container | F.2 |
| `/dev/dri/renderD128` | Bind-mount (render only) | No DRM master | F.3 |
| `/dev/dri/card0` | NOT exposed | Host compositor only | — |
| Wayland socket | Bind-mount | SO_PEERCRED auth | F.3 |
| `/dev/null`, `/dev/zero`, etc. | Standard LXC auto-mount | Default | Existing |
| `/dev/urandom` | Standard LXC auto-mount | Default | Existing |
| `/dev/input/*` | NOT exposed | Host manages input | F.3 (via uinput) |
| `/dev/snd/*` | NOT exposed | PipeWire handles audio | F.3 (via PipeWire) |

---

## 5. What is NOT Allowed

- No direct access to physical block devices (`/dev/sd*`, `/dev/nvme*`)
- No access to `/dev/mem`, `/dev/kmem`, `/dev/port`
- No raw network socket access (container uses veth via lxcbr0)
- No USB device access (`/dev/bus/usb/*`)
- No access to host's BinderFS instance
- No DRM master capabilities
- No `CAP_SYS_RAWIO`, `CAP_SYS_MODULE`, `CAP_SYS_BOOT`