# MAI M3.15.4 — Android Runtime Foundation

**Status:** PLANNED — AWAITING ARCH LINUX BOOT  
**Date:** 2026-11-20  
**Dependency:** Arch Linux installed inside marklinux-main VM (completed — rebooting)

---

## 1. Scope

Implement the MAI Runtime Manager and establish the Android userspace integration foundation. This phase builds on the Arch Linux installation inside the VM.

## 2. MAI Runtime Manager Design

### 2.1 Responsibilities

| Responsibility | Description | Status |
|---------------|-------------|--------|
| Runtime discovery | Detect Android runtime availability (Waydroid/LXC container) | PLANNED |
| Runtime configuration | Configure container name, socket paths, UID mapping | PLANNED |
| Initialization | Start Android container, verify binder/ashmem | PLANNED |
| Service startup | Start Android system services (Package Manager, Activity Manager, SurfaceFlinger) | PLANNED |
| Runtime state tracking | Track stopped/starting/running/stopped/crashed states | PLANNED |
| Health monitoring | Periodic health checks of Android services | PLANNED |
| Failure reporting | Report startup errors with meaningful error types | PLANNED |
| Shutdown | Graceful shutdown of Android container and services | PLANNED |
| Recovery handling | Recover from runtime failures (container restart, service restart) | PLANNED |
| Status exposure | Expose runtime status to other MAI components via API | PLANNED |

### 2.2 Implementation Architecture

```rust
// MAI Runtime Manager - Rust implementation
pub struct AndroidRuntimeManager {
    container_manager: Option<AndroidContainerManager>,
    runtime_state: Arc<RwLock<RuntimeState>>,
    health_monitor: HealthMonitor,
    service_registry: ServiceRegistry,
    config: RuntimeConfig,
}

pub enum RuntimeState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Crashed(String),
}

pub struct RuntimeConfig {
    pub container_name: String,
    pub socket_path: PathBuf,
    pub expected_uid: u32,
    pub health_check_interval: Duration,
    pub auto_restart: bool,
}
```

### 2.3 Integration with Existing Crates

- **mai-android-runtime**: Existing `AndroidRuntime` struct provides app launch/stop via `am start`/`am force-stop` — reuse this
- **mai-core**: `AndroidRuntimeDriver` trait — the Runtime Manager implements this
- **mai-android-platform**: `AndroidContainerManager` — manages the Waydroid/LXC container

### 2.4 Unit Tests Required

| Test | Description |
|------|-------------|
| Runtime state transitions | Stopped → Starting → Running → Stopped |
| Initialization failures | Missing container, missing kernel modules |
| Service startup failures | Binder not available, SurfaceFlinger not started |
| Shutdown | Graceful container shutdown |
| Unexpected process termination | Container crash, service crash recovery |
| Invalid runtime configuration | Bad socket path, invalid UID |

---

## 3. Android Userspace Strategy

### 3.1 Selected Approach: Waydroid Container

Waydroid provides a complete Android system (ART, SurfaceFlinger, Package Manager, Activity Manager, etc.) inside an LXC container. MAI orchestrates the container and integrates via:
- Unix domain socket (SCM_RIGHTS) for DMA-BUF fd transfer
- `lxc-attach` for `am start`/`am force-stop` app lifecycle
- Binder IPC for Android service communication (when kernel modules available)

### 3.2 Why Not Other Approaches

| Approach | Reason Not Selected |
|----------|-------------------|
| AOSP standalone | Requires building full AOSP, not practical |
| Anbox | No longer actively maintained, requires custom kernel |
| QEMU Android Emulator | No KVM in VMware, too slow |
| ChromeOS ARC++ | ChromeOS-specific, not portable |

### 3.3 MAI Independence from Waydroid

MAI's orchestration layer does not depend on Waydroid-specific APIs. The container interface is abstracted through `AndroidContainerManager`, allowing alternative container backends.

---

## 4. Next Steps

1. Verify Arch Linux is bootable inside the VM
2. Install binder_linux-dkms and ashmem-linux-dkms kernel modules
3. Install and configure Waydroid
4. Implement MAI Runtime Manager in Rust
5. Add unit tests for runtime state transitions
6. Verify Android container starts successfully