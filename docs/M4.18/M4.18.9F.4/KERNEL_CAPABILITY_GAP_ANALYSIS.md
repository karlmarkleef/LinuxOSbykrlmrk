# M4.18.9F.4 — Kernel Capability Gap Analysis

Primary saved configuration: `kernel/build/m4.18.9e/config.build`. Runtime artifact: `docs/M4.18/M4.18.9E/logs/serial-run2.log`. These are build/VM artifacts, not a fresh query of a target that could later host LXC.

## Confirmed present in saved 9E configuration

| Capability | Evidence | Meaning / limit |
|---|---|---|
| Binder driver and BinderFS | `config.build:4247-4249`, both enabled; device context string saved | Build supports Binder/BinderFS; VM serial log proves BinderFS mount and protocol 8 in that VM |
| IPC and user namespaces | `config.build:207-208`; `NAMESPACE_AND_CGROUP_RESULTS.md:87-97` | IPC namespace was used for second BinderFS; user namespace test was reported PASS |
| PID/NET/UTS and mount namespace config | `config.build:205-210`; saved namespace report says PID/NET/UTS were not separately unshared | Compile-time options exist; runtime behavior for each is not established by that test |
| Cgroups/memory/PID controllers | `config.build:180,183-184,192`; namespace report `66-74,136-142` | cgroup v2 and memory controller were exercised in 9E VM; no device rule was applied |
| Seccomp and seccomp filter | `config.build:732-733` | Kernel support is present; active container filter is not proven |

## Confirmed absent in saved 9E configuration

| Capability | Evidence | Consequence |
|---|---|---|
| AppArmor kernel support | `# CONFIG_SECURITY_APPARMOR is not set` at `config.build:4551` | AppArmor confinement cannot be enforced by this saved kernel. A profile/config file alone cannot supply missing kernel support. A1.2 is prerequisite to B4d. |
| BPF syscall | `# CONFIG_BPF_SYSCALL is not set` at `config.build:116` | The cgroup2 eBPF device policy described for LXC 6 cannot be loaded on this saved kernel. B4c is blocked on this config. This does not establish the state of a different running kernel. |

## Reported or unresolved capability details

- `CONFIG_CGROUP_BPF` is described as absent in F.3 reports, but a search of the saved `config.build` found no matching line, including no explicit `# CONFIG_CGROUP_BPF is not set`. F.4 therefore classifies this exact Kconfig value **REPORTED / NOT independently verified**. The explicit absence of `CONFIG_BPF_SYSCALL` is enough to block the stated BPF-device-policy path on this saved config.
- WSL's Binder, AppArmor and cgroup/BPF runtime capabilities are recorded by F.2/F.3 but raw WSL outputs are not retained. They remain **REPORTED** here.
- LXC version, host cgroup mode, active device rules and effective AppArmor state for a future LEOS target require fresh target inspection. No LXC target was started in F.4.

## Required fresh target inspection

Before preparing an Android LXC test, capture the running kernel release and config; Binder filesystem registration; actual BinderFS mount capability; namespaces used by the selected config; cgroup2 mount/controllers; BPF device-program support; active LSM list and AppArmor state; seccomp support; and LXC version/config. Save raw output, not only a summary. Runtime enforcement must be tested separately from config presence.

Missing AppArmor weakens mandatory access control. Missing BPF device control means a cgroup2 device allowlist cannot be represented as an enforced LXC device filter using the reported LXC 6 mechanism. Neither gap is fixed by making the container privileged or by adding inert configuration keys. If a disposable IPC test is proposed before these capabilities exist, the residual-risk exception, network/mount isolation and alternative device-access controls need separate security review and explicit authorization; this document does not accept that exception.
