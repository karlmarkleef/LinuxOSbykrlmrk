# M4.18.9F.1 — Final status

## What was done in M4.18.9F.1 (this phase)

1. **Read-only audit** of the kernel binder/BinderFS configuration (9D
   `.config`), the container security posture, and the MAI/Android crates.
2. **Source fixes** (all compile-clean, fmt-clean):
   - `android/mai-input-bridge/src/android_input.rs`:
     - `UINPUT_IOCTL_BASE` corrected to `'U'` (0x55) per
       `<linux/uinput.h>`.
     - `input_id.bustype` corrected to `BUS_VIRTUAL` (0x06).
     - Regression tests added for the ioctl command encodings and struct
       sizes.
   - `android/mai-security-manager/src/lib.rs`: `Capability::value()`
     corrected to the Linux UAPI numbering (0..=40).
   - `android/mai-security-manager/src/capabilities.rs`: `capability_from_value()`
     corrected (off-by-one for indices 17..=40).
   - `android/mai-security-manager/src/seccomp.rs`: real libseccomp wiring
     (ScmpFilterContext, correct ScmpAction variants for libseccomp 0.3.0,
     syscall number range check), plus `load_filter_current_process` and
     `export_bpf_file`.
   - `android/mai-security-manager/src/sandbox.rs`: duplicate capability
     entries removed; regression tests added.
   - `android/mai-security-manager/src/permissions.rs`: duplicate
     `Permission::Location` removed; regression test added.
3. **Policy drafts** (all under `android/security/`, not applied):
   - `marklinux-android.seccomp.conf` (LXC seccomp v2 denylist format)
   - `marklinux-android-lxc-config.template` (least-privilege LXC config)
   - `UID_GID_MAPPING_PROPOSAL.md`
   - `DEVICE_ACCESS_POLICY.md`
4. **Deprecation notices** added to the `mark-android-manager` script copies
   (repo + airootfs); classification documented in
   `ANDROID_MANAGER_USAGE_AUDIT.md`.

## Verification results (WSL `MarkLinuxBuildTools`)

| Check | Command | Result |
|-------|---------|--------|
| `cargo check -p mai-security-manager --tests` | `cd /mnt/h/LinuxOSbykrlmrk/android && cargo check -p mai-security-manager --tests` | PASS (exit 0) |
| `cargo check --workspace` (android) | same dir | PASS (exit 0) |
| `cargo fmt -p mai-input-bridge -p mai-security-manager -- --check` | same dir | PASS (exit 0) |
| `cargo fmt --all -- --check` (android) | same dir | PASS (exit 0) |
| `cargo test -p mai-input-bridge --lib` | same dir | 19 passed, 0 failed (includes 6 new ioctl-encoding tests) |
| `cargo test -p mai-input-bridge --test uinput_integration` | same dir | 5 passed, 0 failed (was 4 passed, 1 failed before the ioctl fix) |
| `cargo test --workspace --exclude mai-security-manager --no-fail-fast` | same dir | exit 0; 190 passed, 0 failed, 0 ignored across crates (details in `MAI_TEST_ACCOUNTING.md`) |

## Known blockers (require separate authorization)

- `mai-security-manager` tests cannot link: missing native `libseccomp`
  (`/usr/bin/ld: cannot find -lseccomp`). Install `libseccomp-dev`.
- `/etc/subuid` and `/etc/subgid` contain overlapping ranges.
- Container `marklinux-android` is privileged, unconfined, with no seccomp
  filter, no cgroup v2 limits, no `/dev/dri`, no Wayland socket.
- AOSP minimal is missing `libcore`, `ICU`, `SQLite`, `system/media`.

## Completion gate

F.1 read-only audit + source fixes + policy drafts are complete and
verified within the granted scope. F.1 can be considered **PARTIALLY
COMPLETE** only for the source/config work; host-level enforcement
(container, subuid/subgid, seccomp application) remains BLOCKED pending
authorization.
