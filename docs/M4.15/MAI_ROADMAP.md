# MAI — Mark Android Integration: Roadmap (M4.15)

**Project:** Mark Linux
**Scope:** Roadmap for Mark Android Integration (MAI) derived strictly from actual source-code and documentation findings
**Date:** 2026-12-03
**Source basis:** `android/MAI/docs/M3.19/*`, `android/MAI/docs/M3.20/*`, `android/MAI/MAI_M3_*FINAL_REPORT.md`, M4.15 initial audit

---

## 1. Current Reality (as of M4.15 audit)

| Question | Answer |
|----------|--------|
| Is MAI implemented as AI/model inference? | **No.** MAI = Mark Android Integration. |
| Is the Android integration source implemented? | **Yes (source-level), with green unit tests.** |
| Is the Android integration runtime validated? | **No.** Blocked by SSH, container, GPU, and resource constraints. |
| Is there an MAI UI in the Live RootFS? | **No.** Correct, because no MAI runtime exists yet. |
| What is the recommended next MAI milestone? | Restore SSH → activate Binder → start Waydroid → validate agent/APK/graphics → integrate UI. |

## 2. Verified Findings That Drive the Roadmap

1. Rust host-side bridge code (Runtime Manager, Graphics Bridge, Window Bridge, Security Manager, Package Manager, Storage/Input/Audio/Notification/Clipboard bridges) is implemented and unit-tested (139 tests passing at M3.18 baseline; M4.15 regression re-confirmed green).
2. Android Agent C++ sources compile for `aarch64-linux-android35` and `x86_64-linux-android35` with NDK r27c.
3. Waydroid is installed in the Arch VM but not started; Binder kernel module installed but not loaded.
4. VM SSH access refused due to invalid systemd unit (`Type=notify-reload`); all runtime phases downstream of SSH are unexecuted.
5. Full AOSP build is not feasible in current VM hardware; architecture deliberately uses hybrid AOSP + MAI host integration.

## 3. Recommended Roadmap

### Phase 0 — Prerequisite repair (immediate)

1. Fix `/usr/lib/systemd/system/sshd.service`: `Type=notify-reload` → `Type=simple`; `systemctl daemon-reload && systemctl restart sshd`.
2. Verify SSH to `marklinux-main` (VM `marklinux-main`).
3. Load `binder_linux` kernel module; verify `/dev/binder` and binderfs.
4. Initialize and start Waydroid container.

### Phase 1 — Host/Agent integration validation

5. Deploy cross-compiled Android Agent to VM.
6. Validate FD transfer (`SCM_RIGHTS`) and first-frame path.
7. Validate graphics bridge (DMA-BUF / `zwp_linux_dmabuf_v1`).

### Phase 2 — Application lifecycle

8. Validate APK install → launch → present → terminate through MAI package manager/lifecycle bridges.

### Phase 3 — End-to-end

9. Run end-to-end integration test (agent → graphics → APK).

### Phase 4 — MAI product integration into Mark Linux desktop

10. Design and build the MAI user-facing surface (dashboard, service status, runtime status, task history, configuration, permissions, diagnostics) **only when a runtime exists**.
11. Integrate MAI status/notifications into the LEOS notification center and control center backends.

## 4. Milestone Sequence (suggested, evidence-based)

| Milestone | Basis | Status at M4.15 |
|-----------|-------|-----------------|
| MAI M3.21 | Immediate blocker removal (SSH/Binder/Waydroid) | Planned — recommended by M3.20 final report |
| MAI M3.22 | Android Agent runtime validation | Planned — pending Phase 0–1 |
| MAI M3.23 | APK lifecycle + graphics validation | Planned — pending prior phases |
| MAI M3.24 | MAI desktop surface integration into LEOS | Planned — requires runtime |

## 5. Honest Limitations

- No runtime validation has been performed for any MAI phase beyond source build.
- No MAI UI exists; any MAI UI work must wait for a real runtime.
- The roadmap deliberately does not invent backend capabilities.

---

*Related: `docs/M4.15/MAI_IMPLEMENTATION_AUDIT.md`, `docs/M4.15/M4.15_FINAL_REPORT.md`.*
