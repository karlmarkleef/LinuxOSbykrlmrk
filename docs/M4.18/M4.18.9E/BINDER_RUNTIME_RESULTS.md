# M4.18.9E — Binder Runtime Results

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Kernel:** `6.6.164-leos-m4.18.9e`
**Date:** 2026-12-07
**Verdict:** **PASS** — BinderFS mounted, `BINDER_VERSION` returned protocol 8,
`BINDER_CTL_ADD` created a working device, and a real one-way transaction was
delivered to a context manager and freed.

---

## 1. What Was Tested

The test binary `tools/leos-binder-smoke/leos-binder-smoke.c` is a static
userspace program that talks to the kernel Binder driver directly. It does not
use Android's libbinder and does not require Android userspace.

Sequence executed by `leos-binder-smoke self`:

1. `BINDER_VERSION` on `/dev/binderfs/binder`.
2. `BINDER_SET_CONTEXT_MGR` on the same device.
3. `BC_ENTER_LOOPER` on the server thread.
4. Fork a client; the client opens the device, maps it, and sends a one-way
   `BC_TRANSACTION` with code `0x4D343138` and a 4-byte payload.
5. The server receives `BR_TRANSACTION`, reads the code/flags/size, then sends
   `BC_FREE_BUFFER`.
6. `BINDER_CTL_ADD` a device named `leos-test` through
   `/dev/binderfs/binder-control`; verify it accepts `BINDER_VERSION`; remove it.
7. Require the context manager, transaction, and allocation all to succeed.

The initramfs runs this once per boot after mounting BinderFS.

---

## 2. BinderFS Mount and Device Inventory

Guest commands:

```sh
mount -t binder binder /dev/binderfs
ls /dev/binderfs
```

Observed:

```text
M4189E: binder_devices=binder binder-control features hwbinder vndbinder
M4189E_STEP_OK=binderfs_mount
```

`binder`, `hwbinder`, and `vndbinder` come from
`CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"`. `binder-control`
is the allocation interface; `features` is the binderfs feature file.

No fixed major/minor was assumed. The mounted instance reported the dynamic
values, and the devices existed as real nodes that could be opened.

---

## 3. BINDER_VERSION

```text
BINDER_SMOKE: VERSION ok protocol=8
```

Protocol version 8 is the 64-bit Binder protocol for this kernel
(`BINDER_CURRENT_PROTOCOL_VERSION 8`). The ioctl succeeded on the kernel's own
device; this is not a compile-time constant check.

---

## 4. Device Allocation Through binder-control

```text
BINDER_SMOKE: CTL_ADD ok name=leos-test major=248 minor=4
BINDER_SMOKE: VERSION ok protocol=8
BINDER_SMOKE: CTL_REMOVE ok name=leos-test
```

- `BINDER_CTL_ADD` created `/dev/binderfs/leos-test`.
- The new device accepted `BINDER_VERSION` (protocol 8), proving it is a
  functional Binder device, not just a node.
- Unlinking it removed the device.
- Major 248 and minor 4 are **dynamic values for this boot**; they are not
  stable ABI numbers and must not be hardcoded.

---

## 5. Real IPC Transaction

```text
BINDER_SMOKE: CONTEXT_MGR ok
BINDER_SMOKE: ENTER_LOOPER ok
BINDER_SMOKE: CLIENT_SENT ok consumed=68/68
BINDER_SMOKE: TRANSACTION ok code=1295266104 oneway=1 data_size=4 sender_pid=0
BINDER_SMOKE: BUFFER_FREED ok
BINDER_SMOKE: SELF ok
```

Interpretation:

| Field | Value | Meaning |
|-------|-------|---------|
| `code` | `1295266104` = `0x4D343138` | the transaction code the client sent |
| `oneway` | `1` | `TF_ONE_WAY` was preserved |
| `data_size` | `4` | the 4-byte payload was delivered |
| `sender_pid` | `0` | correct for a one-way transaction; `binder.c` sets it only for replies (`binder.c:4685-4689`) |
| write consumed | `68/68` | the driver consumed the whole `BC_TRANSACTION` command |
| buffer freed | ok | the server returned the transaction buffer |

This is a real kernel round trip: two processes, one Binder context, one
delivered `BR_TRANSACTION`, one buffer release.

---

## 6. Harness Correction (Run 1 → Run 2)

Run 1 passed every check but the kernel logged:

```text
binder: 121:121 ERROR: Thread waiting for process work before calling
BC_REGISTER_LOOPER or BC_ENTER_LOOPER (state 10)
```

That warning was caused by the test harness reading from Binder without first
entering a looper state. It did not prevent delivery, but it is a harness
defect, so the binary was changed to send `BC_ENTER_LOOPER` after setting the
context manager.

Run 2 (authoritative) contains:

```text
BINDER_SMOKE: ENTER_LOOPER ok
```

and **no** `binder:` error line. The run-1 log is preserved as
`serial-run1.log`; the run-2 log is `serial-run2.log` (SHA-256
`d093527a…`).

---

## 7. Binder in a Separate IPC Namespace

Guest command:

```sh
unshare -i sh -c 'mkdir -p /tmp/bfs2 && mount -t binder binder /tmp/bfs2 \
                  && ls /tmp/bfs2 | grep -q binder-control'
```

Observed:

```text
M4189E_STEP_OK=binder_namespace
```

A second BinderFS instance mounted inside a new IPC namespace and exposed
`binder-control`. This is the kernel-level prerequisite for giving a container
its own Binder device set.

---

## 8. Results

| Level | Check | Result |
|-------|-------|--------|
| 1 | Config symbols present (9D) | **PASS** |
| 2 | BinderFS mounts | **PASS** |
| 3 | `binder`, `hwbinder`, `vndbinder`, `binder-control`, `features` present | **PASS** |
| 4 | `BINDER_VERSION` returns protocol 8 | **PASS** |
| 5 | `BINDER_CTL_ADD` creates a usable device, then removal | **PASS** |
| 6 | Two-process one-way transaction + buffer free | **PASS** |
| 7 | BinderFS in a new IPC namespace | **PASS** |
| 8 | Container bind-mount visibility | **NOT TESTED** (no LXC in this milestone) |

---

## 9. Limitations

- This is a kernel ABI test, not libbinder, service manager, or Android
  framework behavior.
- Only one-way transactions are tested. Replies, file-descriptor passing, death
  notifications, and nested transactions are not covered.
- The context manager is set once per boot; the test is designed for a single
  run per boot.
- No Android SELinux policy or `Binder` access control is exercised.
- The second BinderFS was mounted in a new IPC namespace, not bind-mounted into
  a live container. That belongs to M4.18.9F.

---

## 10. Verdict

| Question | Verdict |
|----------|---------|
| Does BinderFS mount? | **YES — runtime** |
| Are the configured devices present? | **YES — runtime** |
| Does `BINDER_VERSION` work? | **YES — protocol 8** |
| Can a new device be allocated and used? | **YES — runtime** |
| Does a real IPC transaction arrive? | **YES — code, flags, and payload verified** |
| Is the harness free of driver warnings? | **YES — run 2** |
| Is Android/libbinder behavior proved? | **NO — out of scope** |

**Binder runtime result: PASS at the kernel/ABI level.**
