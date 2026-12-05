# MAI M3.9 Phase 8 — General Application Integration Research

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

After the cooperating producer works, investigate acquisition from arbitrary Android applications (not just a cooperating test app). Study SurfaceFlinger, BufferQueue, GraphicBuffer, Hardware Composer, layer management, surface lifecycle, application identity, display composition, and permissions.

Determine feasibility of capturing individual application surfaces without requiring every application to cooperate.

## 2. Approaches Compared

### Approach A: SurfaceFlinger Integration

**Mechanism:** Hook into or extend SurfaceFlinger to intercept app buffers as they pass through its consumer BufferQueue.

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | Very high — modify AOSP system service |
| Permissions | System signature / root |
| Buffer visibility | Full — sees all app buffers |
| Performance | Direct DMA-BUF access, no extra copy |
| Android version dependencies | High — SurfaceFlinger internals change between versions |
| Can capture arbitrary apps | Yes |
| Requires AOSP build | Yes |
| Requires rooted/unlocked device | Yes |

### Approach B: System-Level Android Service

**Mechanism:** A privileged system service that queries SurfaceFlinger or accesses gralloc allocations.

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | High — system service, AIDL/HIDL interfaces |
| Permissions | System signature |
| Buffer visibility | Depends on API surface exposed |
| Performance | Varies by implementation |
| Android version dependencies | Medium |
| Can capture arbitrary apps | Possibly, if API exposes buffers |
| Requires AOSP build | Yes |
| Requires rooted/unlocked device | Yes |

### Approach C: Hardware Composer Integration

**Mechanism:** Hook into HWC HAL to capture DMA-BUF fds at compose time.

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | Very high — vendor-specific HAL |
| Permissions | Root / system |
| Buffer visibility | Full — sees all buffers being composed |
| Performance | Direct DMA-BUF access |
| Android version dependencies | High — HWC HAL versions differ |
| Can capture arbitrary apps | Yes |
| Requires vendor HAL source | Yes |
| Requires rooted/unlocked device | Yes |

### Approach D: Per-Application Cooperating Producer

**Mechanism:** Each app renders into an `AImageReader` whose `ANativeWindow` is shared with the MAI agent (as designed in Phase 3).

| Factor | Assessment |
|--------|-----------|
| Implementation complexity | Moderate — app-level change |
| Permissions | Normal (app-owned buffers) |
| Buffer visibility | Only apps that cooperate |
| Performance | DMA-BUF fd via SCM_RIGHTS |
| Android version dependencies | Low (API 26+) |
| Can capture arbitrary apps | No — requires per-app modification |
| Requires AOSP build | No |
| Requires rooted/unlocked device | No |

## 3. Comparison Summary

| Criterion | A (SurfaceFlinger) | B (System Service) | C (HWC) | D (Cooperating) |
|-----------|-------------------|-------------------|---------|-----------------|
| Arbitrary app capture | Yes | Maybe | Yes | No |
| Implementation complexity | Very high | High | Very high | Moderate |
| Permissions required | System/root | System | Root/system | Normal |
| AOSP build required | Yes | Yes | Yes | No |
| Root/unlock required | Yes | Yes | Yes | No |
| Android version risk | High | Medium | High | Low |
| Performance | Best | Good | Best | Good |
| MAI protocol compatibility | Yes | Yes | Yes | Yes (v1) |

## 4. Security Boundaries

Android security model prevents arbitrary apps from accessing other apps' buffers:
- Each app runs under its own UID (`u0_a*`)
- Binder IPC is mediated by the kernel
- Gralloc allocations are per-app
- SurfaceFlinger is a privileged system service

**Any approach that captures arbitrary app buffers requires system-level privileges.** This has significant security implications:
- Could be used for screen scraping / surveillance
- Violates Android's application sandbox
- Requires explicit user consent and system signature

## 5. Recommendation

**Start with Approach D (Cooperating Producer)** for the initial implementation:
- No AOSP modifications needed
- No root required
- Works with API 26+
- Clearly separates "cooperating app" from "arbitrary app" capability
- Does not overclaim arbitrary app support

**Document Approach A/B/C as future work** with explicit security analysis:
- What system modifications are needed
- What permissions are required
- What Android version compatibility risks exist
- What security boundaries are crossed

## 6. What Must NOT Be Claimed

| Claim | Status | Reason |
|-------|--------|--------|
| "MAI captures any Android app's frame" | NOT CLAIMED | Requires system-level modification |
| "MAI works with all Android apps" | NOT CLAIMED | Only cooperating apps tested |
| "MAI bypasses Android sandbox" | NOT CLAIMED | Would require root/system mods |
| "MAI integrates with SurfaceFlinger" | NOT IMPLEMENTED | Approach A not implemented |

## 7. Files Changed / Created

- `android/MAI_M3_9_PHASE_8_GENERAL_APP_RESEARCH.md` — this document

No source code changes in this phase.

## 8. Next Steps

When the cooperating producer path works:

1. Document the exact limitations of cooperating-app capture
2. Research Approach A (SurfaceFlinger) feasibility on a rooted device
3. Document security implications of each approach
4. Decide whether to pursue system-level integration based on requirements
