# M4.18.9F.4 — Runtime Acceptance Test Matrix

**Design only. None of these tests was executed in F.4.** Each target run must be on an explicitly approved disposable LEOS environment. Save raw command output, exit codes, target identity, configs and timestamps in a versioned evidence bundle; do not use a VM-only result as container evidence.

| Test ID | Test objective | Preconditions | Expected PASS evidence | Failure meaning |
|---|---|---|---|---|
| T01 | Host kernel Binder availability | A1.1 target prepared; no container start required | Running release plus raw config/procfs show Binder driver and BinderFS registered; saved output includes target identity | Wrong kernel, missing driver/filesystem, or insufficient evidence; stop before container work |
| T02 | BinderFS availability/mount | T01 pass; A2/A3 separately approved; user/mount/IPC namespaces verified | Mount record and namespace IDs show a fresh BinderFS instance in target container mount+IPC namespaces | BinderFS unsupported, mount denied, or mount occurred in wrong namespace |
| T03 | Binder device creation/discovery | T02 pass; exact Android contexts agreed | Control-interface result plus dynamic major/minor from runtime and node metadata (owner/mode) | No context device, wrong ownership, hardcoded/stale major, or failed control operation |
| T04 | Intended container visibility | T03 pass; separate disposable container/context available | Target sees only intended BinderFS nodes; comparison inventory shows unrelated container/host contexts absent | Mount/device leakage or incorrect bind mount; stop and investigate isolation |
| T05 | Device access permissions | T03 pass; UID/GID mapping and policy captured | Intended Android identity opens required device; negative test proves unauthorized identity denied; capture identity, errno/result and policy | Permission/mapping/policy mismatch or overly broad access |
| T06 | Inter-container IPC/context isolation | Two disposable containers each have distinct BinderFS contexts; approved test clients | Both contexts independently identify; positive same-context communication succeeds; cross-context access/transaction is absent or denied; retain paired logs and namespace/device IDs | Shared context or cross-container access; isolation gate fails |
| T07 | Real Binder IPC inside Android container | Android userspace ready; T01–T06 pass; A4 approved | In-container client/server transaction log includes peer identity, service/context, transaction code/result and successful buffer cleanup | Kernel node/protocol alone is insufficient; IPC path or Android userspace fails |
| T08 | Android service-manager communication | T07 pass; service-manager service is running | Selected build's test service registers and is looked up/called through its service manager; retain service logs and client output | Android framework/service readiness not established |
| T09 | MAI readiness gate behavior | Lifecycle integration implemented in later source task; unit/integration test harness | Fail-closed results for missing BinderFS, denied device, protocol mismatch, failed IPC and unavailable service; success only after required transaction/service checks | Diagnostic preflight is being mistaken for a runtime gate, or gate can fail open |
| T10 | Cleanup and recovery | Disposable target; preceding tests complete; rollback approved | Test processes exit, BinderFS unmounts with namespace/container teardown, devices/context disappear from that container, host/other test contexts remain intact, target returns to recorded baseline | Residual mounts/processes, leaked devices, changed host state, or recovery procedure inadequate |

### Evidence package minimum

For every test, retain: target/run ID; wall-clock time; running kernel release and config; LXC version and active config; namespace identifiers; cgroup and LSM/seccomp status; UID/GID maps; BinderFS mount table; dynamic device metadata; exact test binary/source revision; raw stdout/stderr and exit code; and before/after state needed to review cleanup. Redact secrets and unrelated host data. If an item cannot be captured without a prohibited or privileged action, mark it NOT EXECUTED and retain the reason.

`BINDER_VERSION` is T01/T03 protocol evidence, not T07 transaction evidence. The saved M4.18.9E disposable-VM transaction is not a substitute for T07.
