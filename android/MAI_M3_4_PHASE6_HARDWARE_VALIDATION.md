# MAI M3.4 — Phase 6: Hardware Validation

**Date:** 2026-11-19  
**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 6 — Hardware Validation  
**Component:** MAI Graphics Bridge, Wayland, NVIDIA, Android runtime  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild) — x86_64

---

## 1. Phase Objective

Execute the hardware validation matrix required for M3.4:

1. Hyprland starts successfully.
2. Wayland connection succeeds.
3. DMA-BUF protocol is available.
4. Android runtime starts.
5. Real Android application starts.
6. Real DMA-BUF is acquired.
7. MAI imports the buffer.
8. Surface appears in Hyprland.
9. Frames update continuously.
10. Resize works.
11. Surface teardown works.
12. Repeated creation and destruction do not leak resources.

Record actual commands, outputs, logs and failures.

Do not fabricate screenshots, benchmark numbers, frame rates or hardware test results.

If hardware validation is impossible, mark it NOT PERFORMED.

---

## 2. Validation Prerequisites (from Phase 0 audit)

| Prerequisite | Phase 0 Status | Required for Phase 6 |
|-------------|----------------|----------------------|
| Native Linux OS (not WSL2) | ❌ UNAVAILABLE | ✅ MUST |
| Working Wayland session + Hyprland compositor | ❌ UNAVAILABLE | ✅ MUST |
| Wayland compositor listening on `$WAYLAND_DISPLAY` | ❌ PARTIALLY AVAILABLE | ✅ MUST |
| DRM/KMS + NVIDIA proprietary driver modeset | ❌ UNAVAILABLE (virtualized) | ✅ MUST |
| Waydroid / Android container runtime | ❌ UNAVAILABLE | ✅ MUST |
| Working graphics stack (gbm/drm/egl) runtime | ❌ PARTIALLY AVAILABLE | ✅ MUST |

---

## 3. Phase 6 Execution Attempt

### 3.1 Commands attempted (all under `wsl -d MarkLinuxArchBuild`)

```bash
# Hyprland presence
which hyprland hyprctl          # → not found
pgrep -a Hyprland               # → no process

# Wayland socket listener
exec 3<>/mnt/wslg/runtime-dir/wayland-0
# → read: No such device or address (ENOENT-style failure, no listener)

# Compositor runtime socket
ls /run/user/*/hypr/            # → no such directory

# Compositor process
ps aux | grep -i hypr          # → no Hyprland process

# Waydroid / container
which waydroid lxc lxc-attach adb am   # → not found

# PipeWire / input / audio
pgrep pipewire; ls /dev/snd; ls /dev/uinput   # → absent

# NVIDIA driver module
lsmod | grep -i nvidia         # → empty (no module loaded in WSL2)

# nvidia-smi
nvidia-smi                      # → OK (virtualized WSL2 NVIDIA device)
```

### 3.2 Result

All hardware-validation prerequisites are **UNAVAILABLE** in the current execution
environment.

No hardware validation steps could be executed:

- No Hyprland instance could be started.
- No Wayland compositor could be connected to.
- No Android container could be started.
- No DMA-BUF could be acquired.
- No frame submission could be exercised.
- No GPU scanout validation could be performed.

---

## 4. Hardware Validation Status

| Validation item | Status | Evidence |
|----------------|--------|----------|
| Hyprland starts successfully | **NOT PERFORMED** | No Hyprland binary / session in environment |
| Wayland connection succeeds | **NOT PERFORMED** | Socket present but no listener |
| DMA-BUF protocol available | **NOT PERFORMED** | No compositor |
| Android runtime starts | **NOT PERFORMED** | No Waydroid/LXC |
| Real DMA-BUF acquired | **NOT PERFORMED** | No Android runtime |
| MAI imports buffer | **NOT PERFORMED** | Dependent on prior items |
| Surface appears in Hyprland | **NOT PERFORMED** | Dependent on prior items |
| Frames update continuously | **NOT PERFORMED** | Dependent on prior items |
| Resize works | **NOT PERFORMED** | Dependent on prior items |
| Surface teardown works | **NOT PERFORMED** | Dependent on prior items |
| No resource leaks | **NOT PERFORMED** | Dependent on prior items |

**Overall hardware validation verdict: NOT PERFORMED — BLOCKED.**

---

## 5. Honest Classification

Per MAI engineering rules, the following classifications are made:

| Category | Classification |
|----------|----------------|
| Hyprland startup | NOT VERIFIED (blocked) |
| Wayland protocol negotiation | NOT VERIFIED (blocked) |
| DMA-BUF import | NOT VERIFIED (blocked) |
| Scanout / presentation | NOT VERIFIED (blocked) |
| Frame pacing / throttling | NOT VERIFIED (blocked) |
| Resize / teardown | NOT VERIFIED (blocked) |

No result above is claimed, extrapolated, simulated, or benchmarked.

---

## 6. Phase 6 Deliverables

- Hardware validation **NOT PERFORMED** — no fabricated data.
- A documented, prioritized validation checklist for native hardware:

1. Install native Linux (Arch or Ubuntu) on the Ryzen 5 5600X / 24 GB RAM / RTX 2060 Super host.
2. Install NVIDIA proprietary driver with `nvidia-drm.modeset=1`.
3. Start a native Wayland session (GDM → Wayland) and confirm `hyprctl info`.
4. Install and start Hyprland; confirm compositor + `zwp_linux_dmabuf_v1` availability.
5. Install Waydroid + Android image; start Waydroid container.
6. Build/run MAI from native Linux; connect bridge to Wayland display.
7. Run the Phase 6 validation matrix (commands listed in Section 3).
8. Collect logs (`logs/surface/MAI_M3_4_VALIDATION_LOG.md`).

---

## 7. Phase 6 Conclusion

Phase 6 hardware validation could not be executed in the current environment.

- **HARDWARE VALIDATED: NO — NOT PERFORMED.**
- Milestone M3.4 must therefore remain classified as **PARTIALLY IMPLEMENTED** at this stage.
- The M3.4 implementation deliverables (Phases 0–5) remain real, compiled, and unit-tested.
- No hardware validation data has been invented or implied.

---

## 8. Next Phase

Proceed to **Phase 7 — Regression and Quality Verification** (`MAI_M3_4_PHASE7_*` or workspace regression run).
