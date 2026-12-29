# M4.18.9F.6 — Open Decisions and Approvals

Every item is unresolved until an explicit decision/evidence is recorded. **No approval is granted by this file.**

| ID | Decision | Current recommendation / evidence | Status / required approver |
|---|---|---|---|
| D01 / A1.0 | Adopt Option A as product architecture? | Recommend LXC inside LEOS, per-container BinderFS; conditional on security, packaging, persistence and F.8 proof | **NOT AUTHORIZED** — user decision required |
| D02 / A1.1 | Which disposable LEOS runtime and exact new paths? | F.5 primary new VMware VM + copied ISO; QEMU fallback unverified; H: resources time-bound | **NOT AUTHORIZED** — exact target/path/resource approval |
| D03 / A1.2 | Rebuild kernel for AppArmor and BPF device control? | Saved 9E config disables AppArmor and BPF syscall; `CONFIG_CGROUP_BPF` detail unresolved | **NOT AUTHORIZED** — kernel scope decision |
| D04 | Security exception instead of A1.2/B4c/B4d? | Not recommended without documented threat review and compensating controls | **NOT AUTHORIZED** — explicit written residual-risk acceptance if pursued |
| D05 | LXC version, packaging and persistent rootfs/data model for LEOS? | Current live-root no-LXC/persistence finding is REPORTED | **NOT VERIFIED** — determine in approved target work |
| D06 / B2-B3 | UID/GID ranges and unprivileged migration plan? | Duplicate ranges reported; raw files not retained | **NOT AUTHORIZED** — exact before/after map and affected users |
| D07 / B4a-B4d | Which active seccomp/AppArmor/cgroup policies and limits? | Kernel support/enforcement gaps documented; no active target config verified | **NOT AUTHORIZED** — separate policy approvals |
| D08 | Android userspace release and minimal component closure? | Select compatible AOSP components; do not sync full AOSP without dependency closure | **NOT VERIFIED** — research/approval before downloads/builds |
| D09 | Required Binder contexts and service-manager contract for chosen Android release? | `binder` base context expected; optional hwbinder/vndbinder not universal | **NOT VERIFIED** — verify against selected release |
| D10 | MAI readiness API and state/error model? | Source confirms missing-driver `Running`, stale transitional states on errors, and state-only pause/resume; require confirmed process/service outcomes and explicit unsupported states | **RECOMMENDED** — design review and separately authorized bounded source task needed |
| D11 | Graphics producer and window model? | Host DMA-BUF receiver/import/Wayland presentation APIs exist, but no production listener start or Android producer was found; Hyprland window matching is explicitly a placeholder | **NOT VERIFIED** — select producer/session model and prove real app frames before graphics claims |
| D12 / A2-A4 | Execute container start, BinderFS and real IPC? | Requires F.7 target, security prerequisites, F.8 run plan | **NOT AUTHORIZED** — separate explicit approval for each operation |
| D13 / B1 | Install `libseccomp-dev`? | Only needed for native-linked security-manager work; no runtime effect by itself | **NOT AUTHORIZED** — named distro/package approval |
| D14 | AOSP sync/build? | Inspect local partial checkout first; dependency closure and storage estimate required | **NOT AUTHORIZED** for large sync/build; no sync in F.6 |
| D15 | APK support boundary and package metadata contract? | Current inspector reports partial ABI observations; install result/metadata are not robustly verified; split APK/APKS unsupported | **NOT VERIFIED** — define supported ZIP/AXML layouts, permission review, metadata source and split policy |
| D16 | Android pause/resume semantics? | Runtime methods only change in-memory state; Android process control behavior depends on selected framework/runtime | **NOT VERIFIED** — implement real operation or return explicit unsupported result |
| D17 | Graphics end-to-end evidence and status vocabulary? | Window, buffer received/imported, and frame presented are distinct; no Android GUI run exists in this revision | **NOT VERIFIED** — require run-bound visual/runtime evidence; synthetic/headless tests cannot be GUI PASS |

## Next explicit user decision

Review `ARCHITECTURE_DECISION.md` and state whether A1.0 adopts Option A as the product architecture. This revision does not infer approval. A1.0 alone would not authorize A1.1, kernel changes, container start, BinderFS, IPC, package installation, AOSP sync or any other listed operation. The lifecycle/APK/graphics implementation tasks and acceptance criteria remain separately scoped for a later decision.
