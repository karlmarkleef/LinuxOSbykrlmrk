# Security Boundary

## Security Model Layers

MAI distinguishes four distinct security boundaries:

```
┌─────────────────────────────────────────────────────────┐
│                    LEOS Host (LEOS Kernel)              │
│  ┌───────────────────────────────────────────────────┐  │
│  │  MAI Host Integration Permissions                  │  │
│  │  (Camera device, Microphone device, Filesystem)   │  │
│  └───────────────────────────────────────────────────┘  │
│                           │                              │
│  ┌───────────────────────────────────────────────────┐  │
│  │  Linux Container Isolation (Waydroid/LXC)         │  │
│  │  Namespaces, Cgroups, Seccomp, Capabilities       │  │
│  └───────────────────────────────────────────────────┘  │
│                           │                              │
│  ┌───────────────────────────────────────────────────┐  │
│  │  Android Application Permissions                   │  │
│  │  (Android PM inside container)                    │  │
│  └───────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────┘
```

## Permission Classification

### 1. Android Application Permissions
- **Owner**: Android Package Manager (inside container)
- **Managed by**: Android framework
- **MAI role**: None (MAI does not grant/revoke Android permissions)
- **Examples**: CAMERA, MICROPHONE, LOCATION, CONTACTS, SMS

### 2. MAI Host Integration Permissions
- **Owner**: MAI Security Manager
- **Managed by**: MAI on host
- **Examples**: Camera device access, Microphone device access, Host filesystem paths, Clipboard access
- **Policy**: Fail-closed; unknown permissions rejected

### 3. Linux Container Isolation
- **Owner**: Waydroid (via LXC)
- **Managed by**: Waydroid container runtime
- **MAI role**: None (MAI does not create container namespaces)
- **Mechanisms**: User/PID/UTS/Net/Mount/IPC namespaces, Cgroups, Seccomp, Capabilities

### 4. Linux Kernel Security Boundary
- **Owner**: LEOS Kernel
- **Managed by**: Kernel configuration
- **Validated**: `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`, `CONFIG_DRM_SIMPLEDRM=y`, `CONFIG_SYSFB_SIMPLEFB=y`

## Security Policies

### File System Access
- Android does NOT get full home directory access
- File sharing only via explicitly allowed bind mounts
- No automatic host filesystem exposure

### Device Access
- Android does NOT get all host devices
- Camera/Microphone access via explicit V4L2/ALSA device binding
- No automatic USB/Bluetooth passthrough

### Network
- Container has isolated network namespace
- No automatic host network access

### APK Signature Policy
- Fail-closed: unverified/unsupported signatures rejected
- Default: `require_verified_signature: true`
- Opt-out requires explicit policy decision (not silent)

## What MAI Does NOT Do

| Not Done | Reason |
|----------|--------|
| VM-equivalent isolation claim | LXC containers share kernel; not VM isolation |
| Bypass Play Integrity | Anti-cheat/environment detection not circumvented |
| Grant Android permissions | Android PM manages app permissions inside container |
| Create container namespaces | Waydroid owns container lifecycle |
| Install APK directly | Android PM is the installer |
| Claim runtime equivalence | No real Android runtime test performed |

## What MAI Does Do

| Done | Implementation |
|------|---------------|
| Host integration permission management | `mai-security-manager` PermissionManager |
| Crash-safe permission persistence | Atomic writes with file locking |
| Cross-process permission consistency | Tested: two-process mutations don't lose updates |
| SELinux contexts | `SelinuxManager` for MAI processes |
| Seccomp filters | `SeccompManager` for syscall filtering |
| Linux capabilities | `CapabilityManager` for capability management |
| APK signature verification | `apk-installer` v2/v3 webpki verification |

## Known Gaps

| Gap | Status | Mitigation |
|-----|--------|------------|
| No runtime security test | NOT VERIFIED | Requires Waydroid installation |
| No container escape testing | NOT VERIFIED | Requires security audit |
| No SELinux policy for MAI processes | NOT IMPLEMENTED | Develop targeted policy |
| No udev rules for device access | NOT IMPLEMENTED | Create rules for camera/mic |

## Testing

Unit tests verify:
- Unknown permission strings fail closed
- Known permission strings resolve correctly
- Cross-process mutations don't lose updates
- Corrupt state fails closed
- Permission persistence is crash-safe

**Runtime security tests require Waydroid** and are NOT VERIFIED in this milestone.
