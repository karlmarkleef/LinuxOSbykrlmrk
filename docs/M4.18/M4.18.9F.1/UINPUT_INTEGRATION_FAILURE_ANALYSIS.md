# M4.18.9F.1 — uinput_integration failure analysis

## Symptom (reproduced)

Command (WSL `MarkLinuxBuildTools`):

```
cd /mnt/h/LinuxOSbykrlmrk/android && cargo test -p mai-input-bridge --test uinput_integration -- --nocapture
```

Result before the fix: `uinput_lifecycle_create_destroy ... FAILED` with

```
uinput device creation should succeed: DeviceInitializationFailed("uinput ioctl set_bit failed: Invalid argument (os error 22)")
```

Environment observations:

- `/dev/uinput` exists (char device, major 10, minor 223), so the test is
  not blocked by a missing node.
- Kernel config: `CONFIG_INPUT_UINPUT=m`.
- The test runs as root, so `/dev/uinput` (root-only, mode 0600) is openable.

## Root cause

The Rust implementation defined the uinput ioctl base character as
lowercase:

```rust
/// Uinput ioctl base character (`'u'` = 117).
const UINPUT_IOCTL_BASE: u32 = b'u' as u32;
```

The kernel UAPI (`kernel/linux-gregkh/include/uapi/linux/uinput.h`) says:

```c
#define UINPUT_IOCTL_BASE	'U'
```

`UINPUT_IOCTL_BASE` is the ioctl *type* nibbles (`bits [8:15]` of the ioctl
request). With the wrong type, every uinput ioctl request carried an unknown
type, so the kernel's uinput ioctl handler rejected it with `EINVAL` before
any bit/setup ioctl could be recognized. The first failing ioctl was the
event-bit setup (`UI_SET_EVBIT`, nr=100).

Secondary defect fixed in the same code path: the `input_id.bustype` field
was set to `0`; it must be `BUS_VIRTUAL` (`<linux/uapi>/input.h`:
`#define BUS_VIRTUAL 0x06`).

## Fix

In `android/mai-input-bridge/src/android_input.rs`:

1. `const UINPUT_IOCTL_BASE: u32 = b'U' as u32;`
2. Added `const BUS_VIRTUAL: u16 = 0x06;` and used it for `input_id.bustype`.

## Regression tests added (same file, `#[cfg(test)] mod tests`)

- `uinput_ioctl_base_matches_uapi` — asserts `UINPUT_IOCTL_BASE == b'U' as u32`.
- `set_bit_ioctl_encodings_match_uapi` — asserts `UI_SET_EVBIT == 0x40045564`,
  `UI_SET_KEYBIT == 0x40045565`, `UI_SET_RELBIT == 0x40045566`,
  `UI_SET_ABSBIT == 0x40045567` (values computed from `_IOW('U', nr, int)`).
- `device_create_destroy_ioctl_encodings_match_uapi` — asserts
  `UI_DEV_CREATE == 0x5501`, `UI_DEV_DESTROY == 0x5502`.
- `dev_setup_ioctl_encoding_matches_uapi` — asserts
  `UI_DEV_SETUP == 0x405C5503` and `size_of::<uinput_setup>() == 92`.
- `abs_setup_ioctl_encoding_matches_uapi` — asserts
  `UI_ABS_SETUP == 0x401C5504` and `size_of::<uinput_abs_setup>() == 28`.
- `bus_virtual_constant_is_correct` — asserts `BUS_VIRTUAL == 0x06`.

## Verification

Command:

```
cd /mnt/h/LinuxOSbykrlmrk/android && cargo test -p mai-input-bridge --test uinput_integration
```

Result: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured`.

Unit tests for the new encodings (part of the same crate's lib tests): 19 passed,
0 failed.

## Remaining limitation

None for this failure. Device-dependent behavior (actually creating the
virtual device, writing events) remains opt-in: the test
`write_input_event_through_uinput` requires `MAI_INPUT_TEST_UINPUT_WRITE=1`
and explicitly does not write host input unless set.
