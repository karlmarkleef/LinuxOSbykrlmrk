# M4.18.5 — Runtime Deployment Strategy Comparison

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-06  
**Status:** ANALYSIS COMPLETE

---

## Executive Summary

This report evaluates three deployment models for the Android runtime on LEOS and recommends **Model B: Android Userspace in LXC Container** as the optimal architecture for the MAI integration.

---

## Deployment Models Compared

### Model A: MAI-Managed Android Userspace (Direct Host Integration)

**Architecture:**
```
LEOS Host
├── MAI Runtime (Rust)
├── Android Userspace (ART, Bionic, Framework) — Direct on Host
├── Graphics Bridge → Wayland
├── Audio Bridge → PipeWire
├── Input Bridge → uinput
└── Binder IPC → Host kernel (binderfs)
```

**Implementation:** Android userspace binaries/libs installed directly on LEOS host filesystem. MAI Runtime manages processes directly via `systemd`/`systemd-nspawn` or direct execution.

| Criterion | Assessment |
|-----------|------------|
| **Security Isolation** | ❌ Poor — Android processes run as host user, full host access |
| **Binder IPC** | ⚠️ Complex — Requires binderfs on host, SELinux conflicts |
| **Graphics Integration** | ✅ Direct — Native Wayland/GBM access |
| **Audio Integration** | ✅ Direct — Native PipeWire access |
| **Input Integration** | ✅ Direct — Native uinput access |
| **Filesystem Isolation** | ❌ None — Shared host filesystem |
| **Resource Limits** | ⚠️ Via systemd/cgroups only |
| **Android Updates** | ⚠️ Complex — Overwrites host files |
| **Rollback** | ❌ Difficult — No snapshot/rollback |
| **SELinux** | ❌ Conflicts — Host vs Android policies |
| **Maintenance** | ❌ High — Host pollution |

**Verdict:** ❌ **NOT RECOMMENDED** — Insufficient isolation for untrusted Android apps.

---

### Model B: Android Userspace in LXC Container (RECOMMENDED)

**Architecture:**
```
LEOS Host
├── MAI Runtime (Rust)
├── LXC Container
│   ├── Android Userspace (ART, Bionic, Framework, System Server)
│   │   ├── SurfaceFlinger → DMA-BUF
│   │   ├── AudioFlinger → vsock → PipeWire
│   │   ├── InputDispatcher → vsock → uinput
│   │   ├── Binder → binderfs/vsock → Host
│   │   └── PackageManager → APK installation
│   ├── binderfs (mounted)
│   ├── vsock (for DMA-BUF/audio/input/Binder)
│   └── Minimal init (Android init)
├── MAI Graphics Bridge → Wayland
├── MAI Audio Bridge → PipeWire
├── MAI Input Bridge → uinput
└── MAI Runtime Driver → LXC commands
```

**Implementation:** Android userspace runs entirely inside an LXC container. MAI Runtime on host orchestrates via `lxc-attach`, `lxc-start`, `lxc-stop`, and vsock for data paths.

| Criterion | Assessment |
|-----------|------------|
| **Security Isolation** | ✅ Strong — Container namespace isolation (PID, NET, MNT, USER, IPC) |
| **Binder IPC** | ✅ Via binderfs in container + vsock bridge to host |
| **Graphics Integration** | ✅ SurfaceFlinger → DMA-BUF → vsock → Host GraphicsBridge |
| **Audio Integration** | ✅ AudioFlinger → vsock → Host PipeWire |
| **Input Integration** | ✅ InputDispatcher → vsock → Host uinput |
| **Filesystem Isolation** | ✅ Complete — Separate rootfs |
| **Resource Limits** | ✅ Via cgroups (memory, CPU, I/O) |
| **Android Updates** | ✅ Atomic — Replace container rootfs |
| **Rollback** | ✅ Snapshots — LXC snapshot/restore |
| **SELinux** | ✅ Isolated — Container SELinux context |
| **Maintenance** | ✅ Low — Container is disposable unit |

**Resource Overhead:**
| Resource | Overhead |
|----------|----------|
| Memory | ~50-100 MB (container init + zygote) |
| CPU | Negligible (namespace overhead ~1-2%) |
| Disk | +2-4 GB (container rootfs) |
| Boot Time | +2-5 sec (container start) |

**Verdict:** ✅ **RECOMMENDED** — Best balance of isolation, integration, and maintainability.

---

### Model C: Direct Host-Integrated Android Userspace (Hybrid)

**Architecture:**
```
LEOS Host
├── MAI Runtime (Rust)
├── Android Userspace Binaries → /opt/android/
├── Android Libraries → /opt/android/lib/
├── Android Framework → /opt/android/framework/
├── binderfs (host kernel)
├── MAI Graphics Bridge → Wayland
├── MAI Audio Bridge → PipeWire
├── MAI Input Bridge → uinput
└── MAI Runtime Driver → Direct process execution
```

**Implementation:** Android userspace binaries installed to `/opt/android/` on host. MAI Runtime executes `app_process` / `system_server` directly via `Command::new()`.

| Criterion | Assessment |
|-----------|------------|
| **Security Isolation** | ❌ Poor — Processes share host namespaces |
| **Binder IPC** | ⚠️ Works via host binderfs |
| **Graphics Integration** | ✅ Direct Wayland/GBM |
| **Audio Integration** | ✅ Direct PipeWire |
| **Input Integration** | ✅ Direct uinput |
| **Filesystem Isolation** | ❌ None |
| **Resource Limits** | ⚠️ Manual cgroups |
| **Android Updates** | ⚠️ File overwrite risk |
| **Rollback** | ❌ Manual backup/restore |
| **SELinux** | ❌ Policy conflicts |
| **Multi-user** | ❌ Single Android user per host user |

**Verdict:** ❌ **NOT RECOMMENDED** — Only viable for trusted, single-app scenarios.

---

## Detailed Comparison Matrix

| Criterion | Model A (Direct Host) | Model B (LXC Container) | Model C (Hybrid Host) |
|-----------|----------------------|------------------------|----------------------|
| **Security Isolation** | ❌ None | ✅ Strong (namespaces) | ❌ None |
| **Binder IPC** | ⚠️ Host binderfs | ✅ Container binderfs + vsock | ⚠️ Host binderfs |
| **Graphics (Wayland/DMA-BUF)** | ✅ Native | ✅ DMA-BUF over vsock | ✅ Native |
| **Audio (PipeWire)** | ✅ Native | ✅ vsock → PipeWire | ✅ Native |
| **Input (uinput)** | ✅ Native | ✅ vsock → uinput | ✅ Native |
| **Filesystem Isolation** | ❌ Shared | ✅ Complete (rootfs) | ❌ Shared |
| **Resource Limits** | systemd/cgroups | ✅ cgroups v2 | Manual cgroups |
| **Android Updates** | ❌ File overwrite | ✅ Rootfs replace | ❌ File overwrite |
| **Rollback** | ❌ Manual | ✅ LXC snapshot | ❌ Manual |
| **SELinux** | ❌ Conflicts | ✅ Container context | ❌ Conflicts |
| **Multi-user** | ❌ Single Android user | ✅ Multiple containers | ❌ Single |
| **Boot Time** | Fast | +2-5 sec | Fast |
| **Memory Overhead** | Minimal | +50-100 MB | Minimal |
| **Disk Overhead** | ~2 GB | +2-4 GB | ~2 GB |
| **Maintenance** | High (host pollution) | Low (container lifecycle) | Medium |
| **Debugging** | Easy (host tools) | Standard (lxc-attach) | Easy |
| **Waydroid Compatibility** | N/A | ✅ Based on Waydroid | N/A |

---

## Security Analysis

### Threat Model

| Threat | Model A | Model B | Model C |
|--------|---------|---------|---------|
| **Malicious APK escapes sandbox** | ✅ Trivial (host access) | ✅ Blocked (namespaces) | ✅ Trivial |
| **Malicious APK reads host files** | ✅ Full access | ❌ Blocked (mount ns) | ✅ Full access |
| **Malicious APK accesses host network** | ✅ Full access | ⚠️ Limited (net ns) | ✅ Full access |
| **Malicious APK accesses host GPU** | ✅ Direct | ✅ Mediated (DMA-BUF) | ✅ Direct |
| **Malicious APK crashes host** | ✅ Possible | ❌ Isolated | ✅ Possible |
| **Binder injection attack** | ✅ Possible | ⚠️ Mediated | ✅ Possible |
| **SELinux bypass** | ✅ Likely | ❌ Enforced in container | ✅ Likely |

---

## Graphics Integration Detail

### Model B DMA-BUF Flow (Recommended)

```
Android Container                          Host
┌─────────────────────────┐               ┌─────────────────────┐
│ SurfaceFlinger          │               │ MAI Graphics Bridge │
│   │                     │               │                     │
│   ▼                     │               │                     │
│ Gralloc (GBM)           │               │                     │
│   │                     │               │                     │
│   ▼                     │               │                     │
│ DMA-BUF fd              │               │                     │
│   │                     │               │                     │
│   ▼                     │               │                     │
│ vsock (SCM_RIGHTS) ─────┼──────────────▶│ import_dmabuf()     │
│                         │               │                     │
└─────────────────────────┘               │ GBM BO → Wayland    │
                                          │ wl_surface.commit() │
                                          └─────────────────────┘
```

**Key Implementation Details:**
- **vsock** (virtio-sock) for container↔host communication
- **SCM_RIGHTS** for DMA-BUF fd passing
- **SurfaceFlinger** must be configured with GBM Gralloc
- **Virtual display** in SurfaceFlinger for headless rendering
- **vsock listener** on host binds to `CID=3` (host) port

### vsock Implementation (Host Side)
```rust
// Host listener
let listener = VsockListener::bind(&SockAddr::new(VMADDR_CID_HOST, PORT))?;

// Accept connection from container
let (stream, _addr) = listener.accept().await?;

// Receive DMA-BUF fd + metadata
let (metadata, fd) = recv_fd_and_metadata(&stream).await?;
```

### vsock Implementation (Container Side)
```rust
// Container connects to host
let stream = VsockStream::connect(&SockAddr::new(VMADDR_CID_HOST, PORT)).await?;

// Send DMA-BUF fd + metadata
send_fd_and_metadata(&stream, &descriptor, fd).await?;
```

---

## Resource Requirements Comparison

| Resource | Model A | Model B | Model C |
|----------|---------|---------|---------|
| **Idle Memory** | ~50 MB | +100 MB | ~50 MB |
| **Runtime Memory (1 app)** | +150 MB | +150 MB | +150 MB |
| **Disk (base)** | 2 GB | +2 GB (rootfs) | 2 GB |
| **Disk (per app)** | +50 MB | +50 MB | +50 MB |
| **Boot Time** | Instant | +3-5 sec | Instant |
| **CPU Overhead** | 0% | ~1-2% | 0% |

---

## Implementation Complexity

| Aspect | Model A | Model B | Model C |
|--------|---------|---------|---------|
| **Setup Scripts** | Simple | Moderate | Simple |
| **Container Management** | N/A | LXC API | N/A |
| **vsock Bridge** | N/A | Required | N/A |
| **Binder Bridge** | Host binderfs | Container binderfs + vsock | Host binderfs |
| **Graphics Bridge** | Direct | vsock → DMA-BUF | Direct |
| **Audio Bridge** | Direct | vsock → PipeWire | Direct |
| **Input Bridge** | Direct | vsock → uinput | Direct |
| **SELinux Policy** | Complex (host) | Standard (container) | Complex (host) |
| **cgroups Setup** | systemd | LXC cgroups | Manual |
| **Network Config** | Host | Container (NAT/bridge) | Host |

---

## Waydroid Comparison

| Aspect | Waydroid | Model B (MAI) |
|--------|----------|---------------|
| **Base** | LXC + systemd-nspawn | LXC (raw) |
| **Init System** | systemd in container | Android init |
| **Graphics** | virgl/GPU passthrough | DMA-BUF → Wayland |
| **Audio** | PulseAudio in container | AudioFlinger → vsock → PipeWire |
| **Input** | uinput in container | InputDispatcher → vsock → uinput |
| **Binder** | binderfs + binder IPC | binderfs + vsock bridge |
| **Lifecycle** | systemd unit | MAI Runtime managed |
| **Updates** | OTA via Waydroid | Rootfs replacement |
| **Integration** | Separate desktop | LEOS desktop integrated |

**Key Difference:** Waydroid runs a full Android *desktop* in a container. MAI Model B runs a *headless* Android userspace integrated into LEOS desktop — individual apps appear as LEOS windows.

---

## Recommendation Summary

| Model | Recommendation | Rationale |
|-------|----------------|-----------|
| **Model A (Direct Host)** | ❌ REJECT | No isolation, host pollution, SELinux conflicts |
| **Model B (LXC Container)** | ✅ **ACCEPT** | Strong isolation, clean integration, maintainable |
| **Model C (Hybrid Host)** | ❌ REJECT | No isolation, host pollution |

### Selected Architecture: **Model B — Android Userspace in LXC Container**

**Justification:**
1. **Security** — Full namespace isolation protects host from malicious APKs
2. **Integration** — DMA-BUF/vsock bridges enable native LEOS desktop integration
3. **Maintainability** — Container lifecycle (start/stop/snapshot/rollback) maps cleanly to app lifecycle
4. **Compatibility** — Mirrors Waydroid architecture but with LEOS-specific integration
5. **Flexibility** — Multiple containers = multiple Android versions/profiles
5. **Standards** — Uses standard Linux container tech (LXC, vsock, binderfs, cgroups)

---

## Next Steps for Model B Implementation

### Phase 1: Container Provisioning (M4.18.6)
1. Create minimal Android rootfs build script
2. Implement LXC container creation/config in `mai-android-platform`
3. Configure binderfs mount in container
4. Set up vsock for DMA-BUF/audio/input/Binder

### Phase 2: Android Userspace Build (M4.18.6-7)
1. Build minimal AOSP (46 modules, ~3 GB source)
2. Build system.img / vendor.img / boot.img
3. Configure init.rc for container environment

### Phase 3: Integration (M4.18.7-8)
1. Implement vsock bridge in mai-android-runtime
2. Implement DMA-BUF receive in mai-graphics-bridge
3. Implement AudioFlinger → vsock → PipeWire
4. Implement InputDispatcher → vsock → uinput
5. Implement Binder bridge (container ↔ host)

### Phase 4: End-to-End Validation (M4.18.8)
1. APK → install → launch → window test
2. Multi-app composition test
6. Audio/input routing test
7. Performance benchmarking

---

## Conclusion

**Model B (LXC Container) is the clear winner** for MAI/LEOS Android integration. It provides the security isolation required for running untrusted APKs while enabling deep integration with the LEOS desktop through well-defined vsock bridges for graphics, audio, input, and Binder IPC.

The existing MAI host-side architecture (GraphicsBridge, AudioBridge, InputBridge, WindowBridge) is designed precisely for this model — it just needs the Android userspace container to drive.