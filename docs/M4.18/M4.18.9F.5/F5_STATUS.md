# M4.18.9F.5 — Disposable Runtime Authorization Package

**Date:** 2026-12-09  
**Verdict:** **COMPLETE — Authorization package prepared; awaiting user approval.**  
**Scope:** documentation and read-only planning only. No deployment was executed.

## Baseline

- Root: `H:/LinuxOSbykrlmrk`; branch `main`; HEAD before/after: `9718e29918c74126348dea7b0d939dce3a088e07`.
- F.5 directory was absent before this task. Correct F.4 path is `docs/M4.18/M4.18.9F.4/`; no duplicate was created.
- Worktree was already heavily changed. Existing F.3/F.4 reports, MAI source, VM artifacts, deleted VMX, and unrelated changes were preserved.
- F.3 remains **COMPLETE — Reconciled within design/documentation scope**. F.4 remains **COMPLETE — Evidence/readiness documentation completed**. Binder IPC inside Android LXC remains **NOT VERIFIED**. Option A remains proposed, not approved.

## Recommendation

- **Primary:** a newly created, dedicated VMware disposable VM booting a separately copied, checksum-verified LEOS ISO. Do not reuse or edit an existing VMX/VMDK/snapshot. Disable shared folders, host-device passthrough, clipboard/drag-drop integration and networking by default. This option has the strongest saved precedent: a prior VMware guest booted LEOS 9E and produced Binder evidence; that evidence is VM-only. Current VMware executable availability was not independently established in this task.
- **Fallback:** a minimal LEOS runtime harness under QEMU only after QEMU availability, target bootability, acceleration mode and acceptable performance are verified. QEMU was not found on the current PowerShell PATH; KVM/`/dev/kvm` and nested virtualization were not probed. The harness is not yet implemented or validated, so it is **NOT VERIFIED** and is not an immediately executable fallback.

Neither option authorizes creation/start. Both require A1.0/A1.1 approval, a selected target, fresh resource checks, and a non-overwriting artifact plan. A1.2/B4d/B4c remain necessary for the stated security target unless a separately reviewed exception is explicitly approved.

## Resource snapshot and stop condition

A read-only `DriveInfo` query of the approved H: volume on 2026-12-09 returned 80,671,350,784 bytes free (about 75.1 GiB of 461.7 GiB total). It is a point-in-time logical-volume reading, not authorization to allocate storage. A prior saved ISO artifact is 2,166,712,320 bytes (about 2.02 GiB); a prior VM design uses a 16 GiB sparse disk, which may grow toward its provisioned limit. Android rootfs size is unknown because no userspace build has been selected. New runtime logs and any snapshots are also unmeasured.

The package proposes a **20 GiB free-space reserve** after allocations. With one ISO copy, a 16 GiB maximum sparse disk, no snapshots, and a conservative 1 GiB planning allowance for logs, the remaining budget for Android rootfs and other artifacts would be roughly 36 GiB at the observed free-space reading. This is a planning calculation, not a guarantee. Recheck H: space and rootfs size immediately before A1.1; stop if projected use breaches the reserve or resource measurements are unavailable. Host free RAM, CPU load and VMware availability were not measured in this task; prior host specs are user-reported, and the 2-vCPU/4-GiB prior VM profile is not evidence of Android workload sufficiency.

## Package contents

The environment comparison, resource rules, security controls, approval sequence, future-only 13-stage runbook, rollback plan, and M4.18.10 entry gate are in the other eight files in this directory. Every approval item remains **NOT AUTHORIZED**. No item is bundled under blanket approval.

## Safety accounting

No VM was created, started, stopped or modified; no container was changed; no Binder device was opened; no BinderFS was mounted; no package, policy, kernel, WSL, ISO, AOSP, disk, boot or service operation occurred. No tests/builds, commits or pushes were performed.
