# M4.18.9F.6 — Container Security Requirements

The statuses below describe saved evidence, not current host/guest runtime state. Changes require the authorization sequence in F.5; no security control was changed in F.6.

| Control | Requirement | Evidence/status | Acceptance proof | Failure policy |
|---|---|---|---|---|
| Privilege | Unprivileged LXC; no host-root identity in container; least capabilities | Current container privileged/no idmap is **REPORTED** in F.3 | Runtime UID/GID maps and identity tests | Reject start unless a separately reviewed test exception exists |
| UID/GID mapping | Non-overlapping subordinate ranges with a reviewed Android identity map | Duplicate ranges **REPORTED**, raw files not retained | Exact host files + mapping tests on disposable target | Block B3/start until resolved |
| BinderFS/device | Per-IPC-namespace BinderFS; no host Binder bind mount; narrow owner/mode | VM kernel test **VERIFIED**, container state **NOT VERIFIED** | Namespace IDs, mount list, dynamic major/minor, positive/negative access tests | Fail closed on leak, wrong namespace or broad permissions |
| Seccomp | Reviewed Android-compatible filter active, no silent fallback | Saved kernel supports seccomp; current empty profile **REPORTED** | Active filter state plus allow/deny/service-start tests | Block if absent or services require unreviewed weakening |
| AppArmor | Enforced profile with BinderFS/device rules | Saved kernel explicitly disables AppArmor | Kernel/runtime/profile evidence and policy deny/allow tests | Block target until A1.2 or explicit written exception |
| Cgroup v2 resources | Effective CPU/memory/PID limits in unified hierarchy | 9E VM tested cgroup v2 memory; container controls not verified | Read effective values and demonstrate enforcement | Block if keys inert or no resource limit |
| Cgroup device policy | Effective allowlist for required devices | `CONFIG_BPF_SYSCALL` disabled in saved 9E config; `CONFIG_CGROUP_BPF` setting unresolved | Verify exact kernel support and attached policy; Binder pass, unrelated-device deny | Block B4c on saved config; no claim from inert keys |
| Mount/filesystem | No host root/home/`/dev` exposure; persistent Android data only in approved guest storage | Active config **REPORTED** | Runtime mount table and VM device map | Abort on unexpected host path/device |
| Network | Disabled for first IPC test unless exact communication need is approved | Current veth/network **REPORTED** | VM NIC state, guest routes and namespace inventory | Abort if host/Internet access exists without approval |
| Host integrations | No shared folders, clipboard/drag-drop, physical disks, USB storage or GPU passthrough | Prior VM design says no shared folders; future target **NOT VERIFIED** | Inspect VM config and guest devices | Abort on unexplained host exposure |

## Security acceptance rule

Binder functionality does not waive confinement requirements. A permissive or unconfined container is not accepted merely because IPC succeeds. On the saved 9E kernel, AppArmor and the BPF syscall prerequisite for the proposed cgroup2 device policy are missing; those are blockers to the stated security target. Any alternative control design requires a documented threat review and separate user approval before runtime work.
