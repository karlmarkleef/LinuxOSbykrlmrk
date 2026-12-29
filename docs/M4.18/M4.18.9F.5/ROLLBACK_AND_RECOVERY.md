# M4.18.9F.5 — Rollback and Recovery

Recovery actions apply only to a specifically approved **new disposable run**. Existing project files, VMs, VMX/VMDK/snapshots, ISOs, logs and WSL data are never rollback targets. If the affected object/path is ambiguous, stop and ask; do not clean up by wildcard.

| Failure | Containment and recovery plan | Evidence / stop condition |
|---|---|---|
| VM boot failure | Power off only the named new VM through its approved control path. Preserve console logs and failed disk/ISO for review; do not retry by overwriting artifacts. Compare ISO hash and guest settings. Rebuild only under a new run ID after approval. | Preserve boot log and config diff. Stop if VM identity or backing disk path is uncertain. |
| Kernel boot failure | Do not replace the known-good kernel or existing ISO. Keep failed versioned artifact and config; boot only the previously approved known-good copy within the disposable VM. If no recovery entry exists, power off and request review. | Save panic/serial output, kernel/config hashes. No bootloader or EFI changes. |
| LXC startup failure | Do not repeatedly start or relax policies. Capture LXC logs and active config, stop only target processes/container if known; return to a clone or guest baseline. | Stop if container ID, cgroup, process or mount scope is ambiguous. |
| BinderFS setup failure | Do not mount on host or bind host BinderFS into container. Capture namespace/mount error; tear down only target container namespace or unmount only a confirmed target mount under separate cleanup authorization. | Verify mount absent in target and host; if host state may have changed, stop and escalate. |
| Binder device permission failure | Do not chmod broadly, change ownership on host nodes, or disable confinement. Record UID/GID maps, node metadata and denial result. Correct only a reviewed disposable clone under A3/B3 approval. | Preserve failed permission evidence; abort A4 until least-privilege access passes. |
| Binder IPC failure | Stop test client/server in target; retain transaction traces and kernel logs. Do not retry against host/another container or claim success from `BINDER_VERSION`. Revert only test service/client inside disposable guest. | Abort on guest instability, unexpected peer, timeout or unclear context identity. |
| Service-manager failure | Preserve Android init/service logs and userspace build ID. Do not substitute a host daemon or mark Binder ready from a raw kernel transaction. Return to Android rootfs baseline after recording. | M4.18.10 remains blocked until service-manager communication passes. |
| Insufficient storage | Stop before new allocations if reserve would be breached. If discovered during a run, shut down named guest cleanly if possible and retain evidence; do not delete ISO/VM/log artifacts to free space. Request a new storage plan. | H: free-space recheck; exact affected path; stop at proposed 20 GiB reserve. |
| Unexpected host resource pressure | Pause/stop only approved disposable guest; do not kill unrelated host processes or WSL/VMs. Re-evaluate guest RAM/CPU after host is stable. | Record host load/memory and guest state using approved read-only observations; no retries until review. |
| Incomplete cleanup | Keep guest powered off; enumerate only the approved run's known mount/process/artifact paths. Cleanup requires exact path list and separate authorization if removal is destructive. Preserve logs first. | If an object may be pre-existing or shared, do not remove it; mark recovery BLOCKED. |

## Recovery invariants

- Evidence is copied/preserved before any cleanup; logs are not deleted to make a run look clean.
- No rollback includes `git clean`, `git reset`, restoring the deleted VMX, altering `.gitignore`, deleting existing ISO/VM/snapshot, modifying WSL/VHDX, or touching Windows C:/physical disks/EFI.
- Preferred recovery is to power off and quarantine the named disposable guest; rebuilding under a new run ID requires a new explicit approval.
- A failed security control is a stop condition, never a reason to weaken policy silently.
