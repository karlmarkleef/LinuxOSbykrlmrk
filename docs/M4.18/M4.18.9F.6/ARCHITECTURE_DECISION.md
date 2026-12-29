# M4.18.9F.6 — Architecture Decision

**Decision state: RECOMMENDED, awaiting A1.0.** The following compares product runtime architectures, not temporary test hosts.

| Option | Binder and isolation | Security / product integration | Cost and evidence | Assessment |
|---|---|---|---|---|
| **A. LXC inside LEOS; per-container BinderFS** | LEOS host kernel supplies Binder; separate IPC namespace and BinderFS context per Android container | Product-integrated; unprivileged LXC, seccomp, AppArmor and cgroup2/device controls can provide boundaries when supported and enforced | Saved 9E LEOS VM proves Binder kernel path, not container path. LEOS live root reportedly lacks LXC/persistent storage; no Android userspace | **RECOMMENDED product architecture**, conditional. Best fit to desktop/audio/input integration without a second guest kernel |
| **B. Direct Android host integration** | Android services/userspace share LEOS host kernel and Binder context; no container IPC namespace boundary | Lowest orchestration overhead but greatly expands privileged host surface, service namespace conflicts and recovery impact | No saved direct-host Android runtime evidence; security model and upgrades undefined | **NOT RECOMMENDED** for product runtime; may be research-only |
| **C. Dedicated Android runtime VM** | Guest has its own kernel/Binder contexts; strong VM boundary | Separate kernel can enable security features, but app-to-LEOS graphics/audio/input integration crosses VM boundary | VM consumes additional memory/CPU/storage; nested virtualization, graphics acceleration, DMA-BUF, audio and input forwarding are not verified | **NOT RECOMMENDED as final product architecture**; possible later alternative if LXC security cannot meet requirements |
| **D. Host BinderFS bind-mounted into LXC** | Shares host Binder contexts/devices and weakens per-container isolation | Requires host mount and privileged device exposure | F.3 comparison rejects it for isolation; no test authorizes it | **REJECTED** for selected isolation objective |

## Recommendation

Adopt Option A as the **proposed product direction**, subject to explicit A1.0 approval and the conditions below. This recommendation is not implementation approval. Use a new disposable VMware VM running copied LEOS media as the proposed test vehicle (F.5); that guest still tests LXC inside LEOS and is not a dedicated Android VM product architecture. QEMU remains an unverified fallback.

## Conditions before product implementation

1. A1.0 adoption decision is recorded.
2. A1.1 target/runtime is specifically authorized and prepared without touching existing VM/ISO artifacts.
3. The running LEOS target has Binder/BinderFS, IPC/user namespaces and the selected security capabilities verified.
4. AppArmor and cgroup2 device enforcement gaps are resolved through A1.2/B4 or an explicit user-reviewed exception; no silent security downgrade.
5. LXC is packaged in a persistent LEOS environment and run unprivileged with reviewed mappings/policies.
6. Per-container BinderFS and real Binder IPC are proven inside the Android LXC.
7. A real Android userspace and service manager are present; MAI gates startup/launch on actual health.

## Evidence distinction

Saved `kernel/build/m4.18.9e/config.build` and `docs/M4.18/M4.18.9E/logs/serial-run2.log` support Binder/BinderFS in the 9E disposable VM. WSL, active LXC config/version, rootfs inventory and subuid observations without raw outputs remain **REPORTED** as classified in F.4. No container Binder IPC or Android service readiness is verified.
