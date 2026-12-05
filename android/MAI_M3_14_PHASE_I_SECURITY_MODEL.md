# MAI M3.14 Phase I — Security Model

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the security architecture for MAI's Android integration. It covers application isolation, peer credential verification, buffer ownership, sandboxing, and privilege separation.

## 2. Security Architecture

### 2.1 Security Goals

| Goal | Description | Implementation |
|------|-------------|---------------|
| Application Isolation | Each Android app isolated from others | UID separation, container namespaces |
| Buffer Integrity | DMA-BUF fd cannot be tampered with | OwnedFd ownership, fd validation |
| Sender Verification | Android agent identity verified | SO_PEERCRED UID check |
| Resource Isolation | Android app cannot access host files | Container namespaces |
| Privilege Separation | MAI components run with minimal privileges | Dedicated service thread |
| Buffer Lifecycle | Buffer not freed before compositor release | wl_buffer.release tracking |

## 2. Peer Credential Verification

### 2.1 SO_PEERCRED Verification

The MAI Socket Listener verifies the Android agent's identity using kernel-provided `SO_PEERCRED`:

```c
struct ucred cred;
socklen_t len = sizeof(cred);
getsockopt(socket_fd, SOL_SOCKET, SO_PEERCRED, &cred, &len);
// credentials.uid - kernel-provided UID
// credentials.gid - kernel-provided GID
// credentials.pid - kernel-provided PID
```

**Security Properties:**
- Kernel-provided, cannot be forged by peer
- Checked before any data is received
- Rejects connections from unauthorized UIDs
- Prevents unauthorized fd transfer

### 2.2 UID/GID Mapping

| Context | UID | GID | Notes |
|---------|-----|-----|-------|
| Android App | u0_a123 (10000+) | u0_a123 (10000+) | Per-app UID in container |
| Android Agent | u0_agent (1001+) | u0_agent (1001+) | Dedicated agent UID |
| MAI Host Listener | root (0) or dedicated | root (0) or dedicated | Host user |
| MAI Graphics Service | root (0) or dedicated | root (0) or dedicated | Dedicated service thread |

**Mapping:** Container UID → Host UID mapping must be configured for user namespaces.

## 3. Buffer Ownership Model

### 3.1 Ownership Chain

```
Android Agent (creates/acquires fd)
    ↓ dup() - independent reference
SCM_RIGHTS (transfers fd reference)
    ↓
MAI Host Listener (receives fd)
    ↓
GraphicsService (owns fd via OwnedFd)
    ↓
WaylandSurface (borrows fd for import)
    ↓
Compositor (imports buffer via zwp_linux_dmabuf_v1)
    ↓
wl_buffer.release (compositor done)
    ↓
AndroidSurface::Drop closes fd
```

**Ownership Rules:**
1. Agent owns fd until `SCM_RIGHTS` send
2. After `dup()` and `SCM_RIGHTS`, host owns the duplicate fd
3. `GraphicsService` owns the fd via `OwnedFd`
4. `WaylandSurface` borrows the fd (does not own it)
5. Compositor imports the fd via `zwp_linux_dmabuf_v1`
6. `wl_buffer.release` signals compositor is done
7. `AndroidSurface::Drop` closes the fd

### 3.2 FD Ownership Rules

| Owner | Duration | Transfer Point |
|-------|----------|----------------|
| Android Agent | Until `dup()` + `SCM_RIGHTS` send | `dup()` creates duplicate |
| MAI Host Listener | Until `GraphicsService` takes ownership | `OwnedFd` transfer |
| GraphicsService | Until `WaylandSurface` borrows fd | Borrow to WaylandSurface |
| WaylandSurface | Borrows fd (does not own) | `wl_buffer.release` event |
| Compositor | Imports fd via `zwp_linux_dmabuf_v1` | `wl_buffer.release` event |
| AndroidSurface::Drop | Closes fd after compositor done | `wl_buffer.release` event |

## 4. Sandboxing

### 4.1 Android Container Isolation

Android applications run inside a container (Waydroid or similar) with:

| Isolation Mechanism | Purpose | Status |
|---------------------|---------|--------|
| User Namespace | UID/GID isolation | Available |
| Mount Namespace | Filesystem isolation | Available |
| PID Namespace | Process isolation | Available |
| Network Namespace | Network isolation | Available |
| Mount Namespaces | Filesystem isolation | Available |
| Seccomp | Syscall filtering | Available (optional) |
| SELinux | Mandatory access control | Not in WSL2 |

### 4.2 MAI Host Isolation

MAI host components run with minimal privileges:

| Component | Privileges | Justification |
|-----------|-----------|---------------|
| Graphics Service | Dedicated user or root | Needs DMA-BUF fd ownership |
| Socket Listener | Dedicated user or root | Needs socket binding |
| Android Agent | Container user (u0_a*) | Runs inside container |
| Wayland Client | Regular user | Wayland compositor access |

## 5. Security Threats and Mitigations

| Threat | Mitigation | Status |
|--------|-----------|--------|
| Unauthorized agent connects to socket | `SO_PEERCRED` UID check | Implemented |
| Malicious fd sent to host | FD validation (exactly one fd) | Implemented |
| Buffer use after compositor release | `wl_buffer.release` tracking | Implemented |
| Android app accesses host files | Container isolation | Depends on container config |
| Agent sends malicious buffer size | Stride validation | Implemented |
| Agent sends malformed header | Header validation (magic, version, length) | Implemented |
| Agent sends too many fds | Exactly one fd validation | Implemented |
| Agent sends wrong format | DRM format validation | Implemented |

## 6. Files Created

- `android/MAI_M3_14_PHASE_I_SECURITY_MODEL.md` — this document

No source code changes in this phase.

## 7. Next Steps

Proceed to Phase M3.14-J — Implementation Roadmap, to create a prioritized implementation roadmap.
