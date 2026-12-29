# M4.18.9F.4 — Evidence & Runtime Readiness Gate

**Date:** 2026-12-09  
**Scope:** evidence reconciliation and future runtime readiness design only.  
**Verdict:** **COMPLETE — Evidence/readiness documentation completed; runtime remains unverified.**

## Baseline

- Repository: `H:/LinuxOSbykrlmrk`; branch `main`.
- HEAD before and after: `9718e29918c74126348dea7b0d939dce3a088e07`, matching the expected reference.
- The worktree was already heavily modified. F.3 reports/source, MAI changes, VM evidence, and a deleted VMX were pre-existing. No cleanup or restoration was done.
- F.3 remains **COMPLETE — Reconciled within design/documentation scope**. Option A remains a proposed architecture. Binder IPC inside Android LXC remains **NOT VERIFIED**.

## Readiness answer

A real Binder IPC test inside Android LXC should not be authorized until all of the following evidence is available for the exact disposable target:

1. The target is a disposable LEOS environment whose **running** kernel release/config matches a reviewed Binder-enabled build; retain raw `uname`, kernel config, namespace, cgroup and LSM outputs.
2. BinderFS mounts inside the target container's IPC and mount namespaces; a Binder context device is created there, and its major/minor and ownership are discovered at runtime rather than assumed.
3. The container is isolated and least-privileged: non-overlapping UID/GID mappings, a tested seccomp policy, enforced AppArmor confinement or a separately reviewed explicit exception, and effective cgroup2 resource/device controls or a separately reviewed exception.
4. LXC version, active configuration, namespace map, effective policies and device permissions are captured from the disposable target. Templates alone are not proof of active configuration.
5. A real Android userspace is present and boots its required services. The current reported Ubuntu rootfs is not Android; Binder kernel smoke alone is insufficient.
6. The MAI lifecycle has an explicit fail-closed readiness policy. `ProtocolVerified` is diagnostic only; a separate in-container transaction and Android service-manager test must pass before launch readiness can be claimed.
7. A4 is explicitly approved after review of the exact plan, isolation boundaries, rollback and evidence capture. A1.0–A3 and security changes remain separate approvals.

The present evidence does not satisfy this gate: LXC-in-LEOS, container BinderFS/device access/IPC, Android userspace and lifecycle integration are not verified. The saved 9E VM test proves only the disposable VM kernel/ABI path.

## Evidence and gaps

See [EVIDENCE_INVENTORY.md](EVIDENCE_INVENTORY.md) for the claim-by-claim matrix. Saved serial logs directly support the 9E VM Binder mount, protocol 8, transaction and second IPC namespace. WSL and current LXC/rootfs/subuid observations remain **REPORTED** because raw outputs are not retained. Cargo results are prior-session reports without raw Cargo transcripts in the inspected M4.18 documentation.

The saved 9E config explicitly enables Binder, BinderFS, user/IPC/PID/NET/UTS namespaces, seccomp, cgroups and memory/PID controllers. It explicitly disables `CONFIG_SECURITY_APPARMOR` and `CONFIG_BPF_SYSCALL`. `CONFIG_CGROUP_BPF` does not appear in the saved config text; F.3 reports it absent, but this reconciliation does not treat that missing line alone as verified absence. `CONFIG_BPF_SYSCALL` being disabled is independently a blocker to loading the cgroup-device BPF policy described in F.3.

## Runtime gate state

| Gate | Current state |
|---|---|
| Kernel Binder/BinderFS | **VERIFIED from saved 9E config and VM log**, not a fresh running target query |
| LEOS BinderFS and transaction | **VERIFIED in disposable VM only** |
| LXC on LEOS kernel | **NOT VERIFIED** |
| Per-container BinderFS/device access/IPC | **NOT VERIFIED** |
| Android userspace/service manager | **NOT VERIFIED; prior report says absent from current Ubuntu rootfs** |
| AppArmor on saved 9E kernel | **BLOCKED** by explicit config setting |
| cgroup2 BPF device policy | **BLOCKED** by explicit `CONFIG_BPF_SYSCALL` setting; `CONFIG_CGROUP_BPF` detail is not explicit in saved config |
| Authorization items A1.0–A1.2, A2–A4, B1–B4 | **NOT AUTHORIZED** |

Acceptance tests are specified but **not executed** in [RUNTIME_ACCEPTANCE_TEST_MATRIX.md](RUNTIME_ACCEPTANCE_TEST_MATRIX.md). Authorization and risks are itemized in [AUTHORIZATION_GATE.md](AUTHORIZATION_GATE.md). The next proposed work is preparation of a versioned disposable target plan and evidence-capture bundle, subject to approval; see [NEXT_MILESTONE_RECOMMENDATION.md](NEXT_MILESTONE_RECOMMENDATION.md).

## Safety accounting

No WSL distribution, container or VMware VM was started. No device was opened for a runtime probe; no BinderFS mount/device creation, package operation, policy change, ISO/kernel build, AOSP sync, privileged command, commit or push occurred. The only filesystem additions are the seven requested F.4 documents and this tracker entry.
