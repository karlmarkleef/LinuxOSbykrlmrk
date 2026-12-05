# MAI Phase 4 — Implementation Plan

## Overview

This plan outlines the implementation roadmap for completing the MAI (Mark Android Integration) workspace based on the Phase 4 architecture audit findings. The audit revealed that while all 11 crates compile, 9/11 contain skeleton/placeholder implementations requiring substantial real implementation work.

## Current State Summary

| Crate | Status | Priority |
|-------|--------|----------|
| mai-core | ✅ COMPLETE | Maintain |
| mark-apk-inspector | ✅ COMPLETE | Maintain |
| mai-graphics-bridge | ❌ SKELETON | P0 - Critical |
| mai-window-bridge | ❌ SKELETON | P0 - Critical |
| mai-input-bridge | ❌ SKELETON | P0 - Critical |
| mai-audio-bridge | ❌ SKELETON | P1 - High |
| mai-security-manager | ❌ SKELETON | P1 - High |
| mai-android-platform | ❌ SKELETON | P1 - High |
| mai-package-manager | ⚠️ PARTIAL | P2 - Medium |
| mai-clipboard-bridge | ❌ SKELETON | P2 - Medium |
| mai-notification-bridge | ❌ SKELETON | P2 - Medium |

## Implementation Milestones

### Milestone 1: Graphics Foundation (Weeks 1-6)
**Objective**: Implement functional GPU graphics stack for Android apps on Wayland

#### Week 1-2: DRM/KMS Foundation
- [ ] Open DRM device (`/dev/dri/renderD128` or primary)
- [ ] Query DRM resources (connectors, encoders, CRTCs, planes)
- [ ] Implement dumb buffer allocation (`DRM_IOCTL_MODE_CREATE_DUMB`)
- [ ] Add buffer mapping via `mmap`
- [ ] Implement buffer destroy (`DRM_IOCTL_MODE_DESTROY_DUMB`)
- [ ] Add atomic modesetting support
- [ ] **Deliverable**: `DrmManager::create_buffer()` returns real DMA-BUF fd

#### Week 3-4: Vulkan Integration
- [ ] Create Vulkan instance with `ash` (VK_KHR_surface, VK_KHR_wayland_surface)
- [ ] Enumerate physical devices, select GPU matching DRM device
- [ ] Create logical device with graphics/compute/transfer queues
- [ ] Implement Vulkan surface creation for Wayland windows
- [ ] Add swapchain creation with `VK_KHR_swapchain`
- [ ] Implement command buffer recording and submission
- [ ] Add fence/semaphore synchronization
- [ ] **Deliverable**: `VulkanManager::create_surface()` returns real `VkSurfaceKHR`

#### Week 5-6: EGL/GLES + DMA-BUF
- [ ] Initialize EGL display from DRM device via `khronos-egl`
- [ ] Choose EGL config matching Vulkan format
- [ ] Create EGL context and surface
- [ ] Implement GLES context creation with version selection
- [ ] Implement DMA-BUF import via `EGL_EXT_image_dma_buf_import`
- [ ] Implement DMA-BUF export via `EGL_EXT_image_dma_buf_export`
- [ ] Add EGLSyncKHR for cross-API synchronization
- [ ] **Deliverable**: End-to-end buffer sharing between Vulkan and GLES

#### Success Criteria for Milestone 1
- [ ] Render triangle on Wayland surface via Vulkan
- [ ] Share buffer between Vulkan (producer) and GLES (consumer)
- [ ] DMA-BUF import/export verified with `drm_info`/`modetest`
- [ ] All graphics modules have zero stub implementations

### Milestone 2: Audio & Input (Weeks 7-10)
**Objective**: Functional audio routing and input event injection

#### Week 7-8: PipeWire Audio Backend
- [ ] Initialize PipeWire context and core
- [ ] Create SPA node for Android audio source
- [ ] Implement stream format negotiation
- [ ] Add buffer management with `spa_buffer`
- [ ] Implement playback and capture streams
- [ ] Add volume/mute controls
- [ ] Handle device enumeration and default device selection
- [ ] **Deliverable**: Audio plays from Android app to PipeWire sink

#### Week 9-10: Input Injection & Wayland Seat
- [ ] Bind to Wayland seat via `wl_seat`
- [ ] Implement keyboard listener (`wl_keyboard`)
- [ ] Implement pointer listener (`wl_pointer`)
- [ ] Implement touch listener (`wl_touch`)
- [ ] Create uinput device via `/dev/uinput` (using `nix` crate)
- [ ] Implement Linux input event injection (`struct input_event`)
- [ ] Complete Linux evdev → Android keycode translation table
- [ ] Add gesture support (swipe, pinch, hold)
- [ ] **Deliverable**: Keyboard/mouse/touch events flow from Wayland to Android

#### Success Criteria for Milestone 2
- [ ] Audio plays from Android app through PipeWire
- [ ] Keystrokes injected into Android container
- [ ] Touch events work on Wayland surface
- [ ] Zero audio/input stubs remaining

### Milestone 3: Security & Containers (Weeks 11-16)
**Objective**: Process isolation, sandboxing, and Android container management

#### Week 11-12: Seccomp & Capabilities
- [ ] Use `libseccomp` crate for BPF program generation
- [ ] Compile filter profiles to BPF bytecode
- [ ] Install filters via `seccomp(SECCOMP_SET_MODE_FILTER)`
- [ ] Implement per-process filter tracking
- [ ] Add `caps` crate integration for capability management
- [ ] Implement capability bounding set manipulation
- [ ] Add ambient capability support
- [ ] **Deliverable**: Android processes run with minimal syscalls/capabilities

#### Week 13-14: Namespaces & SELinux
- [ ] Implement `unshare(CLONE_NEWNS|CLONE_NEWNET|CLONE_NEWPID|...)`
- [ ] Set up mount namespace with private `/dev`, `/proc`, `/sys`
- [ ] Configure network namespace with veth pairs
- [ ] Implement user namespace for UID/GID mapping
- [ ] Add SELinux context transition via `/proc/<pid>/attr/current`
- [ ] Implement SELinux policy loading for MAI domains
- [ ] **Deliverable**: Full namespace isolation for Android containers

#### Week 15-16: Android Container Runtime
- [ ] Implement LXC container lifecycle (create/start/stop/destroy)
- [ ] Set up binderfs mount in container
- [ ] Configure ashmem for shared memory
- [ ] Implement Android image management (download/verify/loop-mount)
- [ ] Add overlayfs/btrfs storage driver selection
- [ ] Implement network bridge + veth + iptables NAT
- [ ] Integrate with graphics/audio/input bridges
- [ ] **Deliverable**: Full Android boot in isolated container with GPU/audio/input

#### Success Criteria for Milestone 3
- [ ] Android app runs in seccomp+namespace sandbox
- [ ] Container starts/stops cleanly
- [ ] GPU acceleration works inside container
- [ ] Audio/input bridges connected to container

### Milestone 4: Integration & Polish (Weeks 17-20)
**Objective**: End-to-end integration, testing, and production readiness

#### Week 17-18: Cross-Crate Integration
- [ ] Wire graphics bridge into window bridge (DamageRegion → DMA-BUF)
- [ ] Connect audio bridge to Android AudioFlinger
- [ ] Connect input bridge to Android InputManager
- [ ] Connect security manager to container spawn
- [ ] Implement unified startup/shutdown sequence
- [ ] Add health checks and recovery

#### Week 19-20: Testing & Documentation
- [ ] Add integration tests for each bridge
- [ ] Performance profiling (latency, throughput, memory)
- [ ] Stress testing (multiple containers, sustained load)
- [ ] Windows compatibility layer (feature-gated stubs)
- [ ] Generate architecture documentation
- [ ] Create deployment/runbook documentation

#### Success Criteria for Milestone 4
- [ ] `cargo test --workspace` passes with meaningful tests
- [ ] End-to-end Android app launch verified
- [ ] Performance meets targets (<16ms frame, <10ms audio latency)
- [ ] Documentation complete

## Technical Dependencies

### Required System Packages (Arch Linux)
```bash
# Graphics
pacman -S libdrm vulkan-icd-loader vulkan-validation-layers mesa
pacman -S wayland wayland-protocols

# Audio
pacman -S pipewire libpipewire spa gst-plugin-pipewire

# Input
pacman -S libinput

# Security
pacman -S libseccomp libcap

# Containers
pacman -S lxc lxcfs binderfs ashmem

# Build
pacman -S base-devel clang llvm pkg-config rust
```

### Required Kernel Configuration
```kernel
CONFIG_DRM=y
CONFIG_DRM_KMS_HELPER=y
CONFIG_DRM_RADEON=m / CONFIG_DRM_AMDGPU=m / CONFIG_DRM_I915=m
CONFIG_DRM_VIRTIO_GPU=m
CONFIG_SECCOMP=y
CONFIG_SECCOMP_FILTER=y
CONFIG_NAMESPACES=y
CONFIG_USER_NS=y
CONFIG_PID_NS=y
CONFIG_NET_NS=y
CONFIG_IPC_NS=y
CONFIG_UTS_NS=y
CONFIG_CGROUP_NS=y
CONFIG_SECURITY_SELINUX=y
CONFIG_ANDROID_BINDERFS=y
CONFIG_ASHMEM=y
CONFIG_ION=y
```

## Resource Requirements

| Resource | Specification |
|----------|---------------|
| GPU | Physical GPU with Vulkan 1.3+ support (AMD/Intel/NVIDIA) |
| RAM | 16GB+ (8GB host + 4-8GB container) |
| CPU | 8+ cores (4 for container) |
| Storage | 50GB+ free (images, overlays, logs) |
| Kernel | Linux 6.1+ with above config |

## Risk Mitigation

| Risk | Probability | Impact | Mitigation |
|------|-------------|--------|------------|
| GPU driver issues | HIGH | Blocks Milestone 1 | Test on AMD (best open driver) first |
| PipeWire API changes | MEDIUM | Delays Milestone 2 | Pin PipeWire version, use stable API |
| LXC/binderfs kernel deps | HIGH | Blocks Milestone 3 | Use kernel with Android patches |
| SELinux policy complexity | HIGH | Delays security | Start with permissive, add policies incrementally |
| Cross-crate integration bugs | HIGH | Delays Milestone 4 | Integration tests early, contract testing |

## Success Metrics

| Metric | Target |
|--------|--------|
| Frame latency (GPU→display) | < 16ms (60 FPS) |
| Audio latency (app→speaker) | < 20ms |
| Input latency (touch→Android) | < 10ms |
| Container start time | < 5 seconds |
| Memory overhead (host) | < 500MB |
| Zero critical clippy warnings | ✅ |
| `cargo test --workspace` pass rate | 100% |

## Team Assignments (Suggested)

| Milestone | Role | Focus |
|-----------|------|-------|
| 1 | Graphics Engineer | DRM/Vulkan/EGL/GLES |
| 2 | Audio/Input Engineer | PipeWire/uinput/Wayland |
| 3 | Security/Container Engineer | seccomp/namespaces/LXC |
| 4 | Integration Engineer | Cross-crate wiring, tests |

## Timeline Summary

```
Weeks 1-6:   ████████████████████████████  Graphics Foundation
Weeks 7-10:                    ████████████████████  Audio & Input
Weeks 11-16:                                 ████████████████████████████  Security & Containers
Weeks 17-20:                                                     ████████████████  Integration & Polish
```

**Total Duration**: ~20 weeks (5 months)
**Start Date**: 2026-11-18
**Target Completion**: ~2027-04-15

---

*Plan created: 2026-11-18*
*Based on: MAI Phase 4 Architecture Audit*
*Environment: WSL2 Arch Linux, Rust 1.99.1*