# M4.18.9F.5 — Resource Preflight Plan

This is a gate to complete immediately before requesting A1.1. No VM/storage allocation was performed for F.5.

## Current read-only observation

On 2026-12-09, `.NET DriveInfo` queried only the approved H: project volume and returned:

- Capacity: 495,809,720,320 bytes (about 461.7 GiB).
- Available: 80,671,350,784 bytes (about 75.1 GiB).
- Drive type: local fixed volume; ready at query time.

This is a fresh but time-bound filesystem observation, not a physical-disk inventory and not permission to allocate. No physical disks or C: were queried. Re-measure immediately before a later approved operation; do not reuse this figure as current authorization evidence.

## Storage planning model

| Component | Basis | Planning amount / state |
|---|---|---|
| One additional ISO copy | Existing LEOS 9E ISO artifact is 2,166,712,320 bytes | **Known lower-bound estimate:** about 2.02 GiB; verify exact selected ISO size/hash first |
| New virtual disk | Prior disposable VM design provisions 16 GB sparse VMDK | **Planning ceiling:** up to 16 GiB guest-visible allocation; sparse host usage grows with writes, so do not budget only prior 2.7 MB usage |
| Snapshots | Prior test design specifies none | Planned 0 GiB; if a snapshot is requested, stop until its maximum delta/storage is bounded and separately approved |
| Logs/evidence | Prior serial logs are about 57.6 KB each; Android/LXC logs may be larger | **Planning allowance:** cap at 1 GiB for initial run, rotate/stop before cap; actual size unverified |
| Android rootfs and `/data` | No userspace selected or built | **Unknown / BLOCKER:** obtain exact artifact sizes and data-growth ceiling before authorization |
| Build/staging/temp | Depends on whether ISO is copied or any image is assembled | No build in A1.1 by default; assign separate location/size and approval if required |

Recommended minimum reserve: **20 GiB free on H:** after the projected maximum allocations. This is a conservative project policy proposal, not a vendor requirement. Under the observed free-space reading, one ISO copy (2.02 GiB), a full 16 GiB virtual-disk allocation, no snapshots and 1 GiB log allowance would leave about 56.1 GiB; after the 20 GiB reserve, about 36.1 GiB remains for Android rootfs, `/data` and other artifacts. Since their sizes are unknown, this calculation is not a pass. If rootfs/data estimates plus all allocations breach the reserve—or are not known—**STOP** and revise the target plan.

## CPU and memory gate

- A prior LEOS 9E disposable VM used 2 vCPU and 4096 MiB RAM and successfully exercised kernel/Binder smoke. This is saved design evidence, not proof that Android userspace or LXC will fit.
- Prior host figures (Ryzen 5 5600X, 24 GB RAM, RTX 2060 SUPER) are **REPORTED**, not remeasured in F.5. Current free memory, CPU load, VMware presence and virtualization mode are **NOT VERIFIED**.
- Before A1.1, verify available host RAM/CPU using an approved read-only method and select guest RAM/vCPU from the chosen Android build's documented minimum plus measured headroom. Do not assume nested virtualization or GPU/device passthrough.
- Stop if the host would be overcommitted, if the guest cannot receive its planned memory without paging pressure, or if resource headroom cannot be demonstrated.

## Artifact and retention policy

- Confirm destination paths under `H:\LinuxOSbykrlmrk\MAI\VMs\<new-run-id>\` and a unique copied ISO name before creation. Never reuse an existing name or overwrite an ISO.
- Record source ISO path, byte size and SHA-256; verify the copy hash matches before boot. Store the VMX/VMDK and run logs only in the new approved test directory.
- No snapshots by default. Do not enable shared folders or host disk passthrough. Keep the guest network disabled unless a separately approved requirement needs it.
- Retain logs, configs, checksums and final test summary under a versioned run ID. Set an explicit retention/owner decision; cleanup is never automatic.

## Pre-authorization checklist

1. Recheck H: available space and reserve on the day of request.
2. Resolve exact ISO and Android rootfs/data sizes; include VM disk maximum, log cap, snapshot policy and any staging data in the total.
3. Verify current host RAM/CPU headroom and VMware/QEMU capability without starting a VM or WSL.
4. Confirm new unique paths do not exist and preserve all current VM/ISO artifacts.
5. Attach the resulting estimate and stop/go decision to A1.1; if any value is unknown, request no resource-consuming approval yet.
