# M4.18.9F.1 — Remaining Security Bugs

Status: audit + source fixes completed in this session; several items
remain OPEN until they require host/container changes outside the granted
read-only scope.

## Fixed in this session (source, verifiable)

| File | Defect | Fix |
|------|--------|-----|
| `android/mai-input-bridge/src/android_input.rs` | `UINPUT_IOCTL_BASE` was `'u'` (0x75) instead of `'U'` (0x55), so every uinput ioctl was rejected with `EINVAL` (root cause of the reproducible `uinput ioctl set_bit failed: Invalid argument (os error 22)`). | Use `b'U' as u32`. |
| `android/mai-input-bridge/src/android_input.rs` | `input_id.bustype` was `0`; the kernel value for a virtual input device is `BUS_VIRTUAL = 0x06`. | Added `const BUS_VIRTUAL: u16 = 0x06;` and used it. |
| `android/mai-security-manager/src/sandbox.rs` | `minimal.dropped_capabilities` contained duplicates (`CAP_SYS_RAWIO`, `CAP_SYS_ADMIN`, `CAP_SYS_RESOURCE`). | Deduplicated; added regression test. |
| `android/mai-security-manager/src/permissions.rs` | `initialize()` listed `Permission::Location` twice. | Removed the duplicate; added regression test `initialize_policies_follow_is_dangerous`. |
| `android/mai-security-manager/src/lib.rs` | `Capability::value()` had wrong/colliding numbers (e.g. `CAP_NET_RAW`=12, `CAP_IPC_OWNER`=15, `CAP_SYS_ADMIN`=21, `CAP_CHECKPOINT_RESTORE`=40). | Corrected to the kernel UAPI numbering (0..=40). |
| `android/mai-security-manager/src/capabilities.rs` | `capability_from_value()` was off by one from index 17 onward (e.g. `17 => CAP_SYS_CHROOT` instead of `CAP_SYS_RAWIO`). | Corrected to the kernel UAPI numbering (0..=40). |

## Known naming inconsistency (not changed to preserve API compatibility)

- In `lib.rs`, the variant `Capability::IpMRoute` is mapped to syscall number
  15, but the real Linux capability at 15 is `CAP_IPC_OWNER`
  (see `kernel/linux-gregkh/include/uapi/linux/capability.h`).
- `capability_from_value()` correctly decodes 15 as `CAP_IPC_OWNER` (from the
  `caps` crate). Renaming the enum variant `IpMRoute` to `IpcOwner` would be
  an API-breaking change; it is deferred.

## Remaining open items (require separate authorization)

1. **Native `libseccomp` missing on the build host.** All `mai-security-manager`
   tests (including the new sandbox/permissions regression tests) cannot link
   or run: `cannot find -lseccomp`. Install requires authorization.
2. **`/etc/subuid` / `/etc/subgid`** have overlapping ranges
   (`karlmark1337:100000:65536`, `root:100000:65536`).
3. **Container `marklinux-android`** is privileged, unconfined, with no seccomp
   filter, no cgroup v2 resource limits, no `/dev/dri`, no Wayland socket.
   All require container reconfiguration (not permitted in this phase).
4. **AOSP minimal tree** is missing `libcore`, `ICU`, `SQLite`, and
   `system/media`; missing dependency closure blocks full runtime build.
5. **`mark-android-manager`** is deprecated (stock Waydroid wrapper) and kept
   only for historical compatibility.

## Verification of the fixed tables

Both `Capability::value()` in `lib.rs` and `capability_from_value()` in
`capabilities.rs` were cross-checked against
`kernel/linux-gregkh/include/uapi/linux/capability.h` (CAP_CHOWN=0 … CAP_CHECKPOINT_RESTORE=40).
