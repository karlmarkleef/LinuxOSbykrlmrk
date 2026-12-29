# LEOS Binder smoke test

Static userspace binary used by the M4.18.9E disposable validation VM to prove
that the LEOS kernel's Binder driver works without Android userspace.

It tests four distinct levels:

| Command | Level | What it proves |
|---------|-------|----------------|
| `version <device>` | driver liveness | `BINDER_VERSION` ioctl succeeds and returns a protocol version |
| `add <binder-control> <name>` | device allocation | `BINDER_CTL_ADD` creates a named binderfs device with dynamic major/minor, the device is usable, and it can be removed |
| `transaction <device>` | IPC | a forked client sends a real one-way `BC_TRANSACTION` to a context manager, which receives `BR_TRANSACTION` |
| `self <device> <binder-control>` | all of the above, in one run |

A successful compile is **not** runtime evidence. Run it inside the VM booted
with the target kernel.

## Build

```bash
make -C tools/leos-binder-smoke
```

The Makefile includes the kernel UAPI headers from
`kernel/linux-gregkh` and links statically so the binary can run in a minimal
initramfs. Override `KERNEL=` if the source tree is elsewhere.

## Run

```bash
mkdir -p /dev/binderfs
mount -t binder binder /dev/binderfs

# individual checks
tools/leos-binder-smoke/leos-binder-smoke version /dev/binderfs/binder
tools/leos-binder-smoke/leos-binder-smoke transaction /dev/binderfs/binder
tools/leos-binder-smoke/leos-binder-smoke add /dev/binderfs/binder-control leos-test

# combined
tools/leos-binder-smoke/leos-binder-smoke self \
    /dev/binderfs/binder /dev/binderfs/binder-control
```

Expected final line: `BINDER_SMOKE: SELF ok`.

## Scope and limitations

- One-way transactions only; this is a kernel ABI test, not libbinder.
- The context manager can be set once per Binder context. Run the transaction
  test once per boot, or reboot between runs.
- No death notifications, file descriptors, or service manager integration.
- Do not use this as a production Binder implementation.
