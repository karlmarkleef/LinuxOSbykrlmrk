# M4.18.9F.4 — Binder Runtime Prerequisites

The checklist defines what a future **disposable LEOS target** must establish before A4 can be considered. Current state is not assumed from a template or old live-system report.

## Kernel and host

- [ ] Capture running kernel release and exact config; verify Binder driver and BinderFS are enabled and actually registered.
- [ ] Confirm `BINDER_VERSION` compatibility with the selected Android userspace. Saved 9E VM returned protocol 8, but the Android release's requirement is not selected/verified.
- [ ] Verify user, IPC, mount, PID, network and UTS namespaces that the exact LXC configuration will use. The 9E VM tested user/mount/IPC and cgroup v2; some other namespace types were not separately unshared in the saved report.
- [ ] Verify cgroup v2 is mounted and the resource controllers selected by the reviewed LXC config are available and enforced.
- [ ] For device isolation, require a running kernel that supports the LXC device policy actually selected. Saved 9E explicitly disables `CONFIG_BPF_SYSCALL`; therefore the F.3 LXC-6 cgroup2 eBPF device policy cannot be assumed available there. `CONFIG_CGROUP_BPF` is reported absent but needs an explicit config artifact.
- [ ] For AppArmor confinement, require kernel support, enabled runtime LSM, userspace/profile loaded, and a denying/allowing policy test. Saved 9E explicitly disables `CONFIG_SECURITY_APPARMOR`.
- [ ] Seccomp support is enabled in the saved config, but require an actual reviewed filter, active filter evidence and compatibility tests. Kernel capability alone is not enforcement.
- [ ] Capture `CONFIG_ANDROID_BINDER_IPC`, `CONFIG_ANDROID_BINDERFS`, LSM/BPF/cgroup settings and running-kernel identity from the target, not just build config.

## Container and BinderFS

- [ ] Record exact LXC version/build, `lxc-info`, active config, included config files, host and container namespace identifiers, cgroup path, and effective policies.
- [ ] Use a disposable, unprivileged container with non-overlapping subordinate UID/GID ranges verified on the actual host. F.3's duplicate range finding is REPORTED; no raw file is retained.
- [ ] BinderFS is mounted from inside the container's mount and IPC namespaces. Each test container receives a distinct BinderFS instance/context; never substitute a host BinderFS bind mount for this design.
- [ ] Create only the Binder context devices required by the selected Android build using BinderFS control interface. Record discovered dynamic major/minor and ownership/mode; do not hardcode a major.
- [ ] Confirm the intended node is visible only in the target container and that another container cannot access or transact through its context.
- [ ] Set device permissions consistent with the chosen user namespace and Android service/app identities; prove the intended process can open the node and unauthorized identities cannot.
- [ ] Require an effective seccomp policy and resource controls. Require enforced AppArmor and device control unless the user separately reviews and accepts a documented, isolated test exception.
- [ ] Avoid host `/dev`, user-home, or unrelated host mounts. Document network isolation and a recovery/rollback path for the disposable target.

The current root-level LXC template is a proposal, not proof of active settings. F.3 reports a privileged container, unconfined AppArmor, empty seccomp profile and cgroup-v1 keys; these are REPORTED observations and are not acceptable target settings without fresh evidence and review.

## Android userspace

- [ ] Identify the exact Android userspace build and its Binder context/device expectations; do not assume `hwbinder` or `vndbinder` is required for every build.
- [ ] Verify Android init completes and the build's required core services start, including `servicemanager` and the selected framework/runtime services.
- [ ] Verify ART, Bionic and framework readiness according to the selected build's own release artifacts and startup criteria. No paths, service names beyond the required service-manager concept, or readiness command are prescribed here because no Android userspace has been selected.
- [ ] Verify service-manager registration and lookup of a test service over Binder from inside the same Android container.
- [ ] Distinguish a bare Ubuntu rootfs from Android: the prior F.3 inspection reports Ubuntu 22.04.5 and no `/system`, ART, `am`, `servicemanager`, `surfaceflinger` or APKs. That is REPORTED rather than independently inventoried in F.4.

## MAI integration

- [ ] `BinderPreflight` must run inside the container namespace for container claims. A host invocation reports host state only.
- [ ] Treat `ProtocolVerified` as “device answered `BINDER_VERSION`,” not IPC success. The detector never promotes itself to `IpcVerified`.
- [ ] Implement a separate MAI lifecycle gate that requires structural readiness plus a real in-container transaction and Android service-manager test. It must fail closed on missing/unknown evidence, denied access, missing devices, protocol mismatch, or failed service transaction.
- [ ] Until that integration exists, preflight is diagnostic-only and must not be represented as a launch gate. No production caller was found in the inspected Rust tree.
- [ ] Save structured preflight result, kernel release, namespace identity, device metadata, service test result, and exact binary/source version with the runtime evidence bundle.

## Authorization boundary

Passing this checklist does not itself authorize infrastructure operations. A1.0/A1.1/A1.2 and B1–B4 are separate decisions; A2, A3 and A4 each require explicit approval. See `AUTHORIZATION_GATE.md`.
