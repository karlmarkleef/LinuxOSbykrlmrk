# M4.18.9F.1 — `mai-security-manager` implementation review

Scope: review of the recent changes to
`android/mai-security-manager/src/{lib.rs, capabilities.rs, seccomp.rs,
sandbox.rs, permissions.rs}`.

Verified via `cargo check -p mai-security-manager --tests` (PASS, exit 0,
warnings only) and `cargo fmt -p mai-security-manager -- --check` (PASS).

## 1. Capability numeric mapping vs Linux UAPI

Source of truth: `kernel/linux-gregkh/include/uapi/linux/capability.h`.

`Capability::value()` in `lib.rs` (after fix) and `capability_from_value()`
in `capabilities.rs` (after fix) both now map 0..=40 exactly as in the UAPI
header (CAP_CHOWN=0 … CAP_CHECKPOINT_RESTORE=40, CAP_LAST_CAP=40).

Consistency check (manual): every number in the two tables matches the UAPI.
Known naming defect (not changed, API-compat): the `lib.rs` variant
`Capability::IpMRoute` carries value 15, but the real capability at 15 is
`CAP_IPC_OWNER`. Renaming would be a breaking API change; deferred.

## 2. Seccomp action mapping

`to_scmp_action` in `seccomp.rs` now maps the crate's `SeccompAction`
variants to the `libseccomp` 0.3.0 `ScmpAction` variants correctly:

| Crate action | libseccomp 0.3.0 action |
|--------------|------------------------|
| `Kill` | `ScmpAction::KillProcess` (0.3.0 has no `Kill`) |
| `KillThread` | `ScmpAction::KillThread` |
| `Errno(n)` | `ScmpAction::Errno(n)` (i32) |
| `Trap` | `ScmpAction::Trap` |
| `Trace` | `ScmpAction::Trace(0)` (u16 payload) |
| `Allow` | `ScmpAction::Allow` |
| `Notify` | `ScmpAction::Notify` |

## 3. Syscall resolution

Rules carry `syscall: i64`. `ScmpSyscall::from` in libseccomp 0.3.0 accepts
`i32` only. The code now converts via `i32::try_from(rule.syscall)` and
returns a `SecurityError::SeccompFilterError` for out-of-range values
instead of truncating.

## 4. Filter construction

`build_scmp_filter`:

1. `ScmpFilterContext::new_filter(default_action)` (0.3.0 constructor name).
2. `add_arch` for each `filter.architectures` entry, mapping
   `AUDIT_ARCH_X86_64` → `ScmpArch::X8664`, `AUDIT_ARCH_I386` →
   `ScmpArch::X86`, unknown → `ScmpArch::Native`.
3. `add_rule` for each rule with the mapped action and syscall.

`ScmpFilterContext::load()` installs the filter into the current process.
New public methods:

- `SeccompManager::load_filter_current_process(&filter)` — irreversible,
  loads into the current process only.
- `SeccompManager::export_bpf_file(&filter, path)` — exports the filter as a
  BPF binary file for LXC's `lxc.seccomp.profile` (not applied here).

## 5. BPF export behavior

libseccomp 0.3.0's `export_bpf` requires a raw file descriptor
(`T: AsRawFd`). The code therefore:

- `build_bpf_program` writes the BPF bytecode to an anonymous memfd
  (helper `anonymous_memfd`, `File::from_raw_fd` with documented SAFETY),
  rewinds, and reads the bytes back.
- `export_bpf_file` exports directly into a `File` (also `AsRawFd`).

The memfd `File` is closed on drop; no fd leak.

## 6. Error propagation

All fallible operations (new_filter, add_arch, add_rule, load, export_bpf)
map to `SecurityError::SeccompFilterError` with the underlying libseccomp
error. `apply_bpf_to_process` returns an explicit error for a PID other
than the current process (seccomp filters can only be installed by the
target process itself); callers must use `export_bpf_file` for
container targets.

## 7. Platform-specific compilation

The crate requires Linux (uses `libc`, `libseccomp`, `nix`, `caps`).
`cargo check -p mai-security-manager --tests` passes; however, linking the
test binaries fails in this environment because the native `libseccomp`
shared library is not installed (`/usr/bin/ld: cannot find -lseccomp`).
Therefore the tests for this crate (including the new sandbox/permissions
regression tests) are BLOCKED in this environment and must be run after
`libseccomp-dev` is installed (requires separate authorization).
