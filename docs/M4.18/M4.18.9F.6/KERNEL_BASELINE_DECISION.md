# M4.18.9F.6 — Kernel Baseline Decision

## Proposed baseline

Use **LEOS `6.6.164-leos-m4.18.9e`** as the saved Binder-capable investigation baseline because the repository contains a build config and disposable-VM boot/serial evidence for it. This is not a claim that the currently running LEOS product kernel has been freshly inspected, and it is not approval to boot/build a kernel.

| Requirement | Saved evidence | Decision status |
|---|---|---|
| Binder driver + BinderFS | `kernel/build/m4.18.9e/config.build:4247-4249` has `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`, configured contexts `binder,hwbinder,vndbinder`; serial log `serial-run2.log:787-800` shows mount/device and protocol/transaction markers | **VERIFIED** in saved config and 9E disposable VM only |
| Protocol compatibility | `serial-run2.log:789,796` reports protocol 8 | **VERIFIED** for saved VM; selected Android userspace compatibility **NOT VERIFIED** |
| IPC/user namespaces | `config.build:207-208`; `NAMESPACE_AND_CGROUP_RESULTS.md:87-97,140` | **VERIFIED** for tested user/IPC namespace paths; container model still needs runtime verification |
| Mount/PID/NET/UTS namespace support | `config.build:205-210`; F.4 namespace report notes PID/NET/UTS were not separately unshared | Config support **VERIFIED**; runtime behavior on target **NOT VERIFIED** |
| Cgroup v2 resource controls | `config.build:180,183-184,192`; 9E namespace report lines 66-74 | Memory/PID-related config and VM cgroup v2 memory test **VERIFIED**; device policy not tested |
| Seccomp | `config.build:732-733` enables seccomp/filter | Kernel support **VERIFIED** in saved config; active policy/enforcement **NOT VERIFIED** |
| AppArmor | `# CONFIG_SECURITY_APPARMOR is not set` at `config.build:4551` | **VERIFIED absent** in saved build config; mandatory AppArmor confinement requires A1.2 or a separately accepted exception |
| BPF syscall for cgroup device policy | `# CONFIG_BPF_SYSCALL is not set` at `config.build:116` | **VERIFIED absent** in saved build config; blocks the reported LXC cgroup2 eBPF device policy on this config |
| `CONFIG_CGROUP_BPF` | No matching line in saved config; F.3 says absent | **REPORTED**, not independently verified as disabled; inspect a complete matching config/source before setting target requirement |

## Baseline decision

The saved 9E configuration is suitable for Binder kernel/ABI investigation but **does not meet the proposed production security baseline** because AppArmor and BPF syscall support are absent. The security target is:

- Binder driver and BinderFS enabled.
- IPC and user namespaces enabled; all namespaces required by active LXC config runtime-tested.
- Cgroup v2 resource controllers selected and proven effective.
- Seccomp filter capability plus a reviewed, active Android-compatible policy.
- AppArmor kernel/runtime support and an enforced reviewed profile, unless a separately reviewed exception is explicitly accepted.
- BPF device-controller support needed by the selected LXC/device-policy implementation, verified from the exact config and by attach/allow/deny tests; do not assume `CONFIG_CGROUP_BPF` from a missing line.

Any kernel configuration change/build is A1.2 and **NOT AUTHORIZED**. A fresh running-kernel/config capture is required after any later approved preparation.
