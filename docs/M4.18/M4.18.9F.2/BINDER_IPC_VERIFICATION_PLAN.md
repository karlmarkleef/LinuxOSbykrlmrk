# M4.18.9F.2 — Binder IPC Verification Plan

**Status:** PLAN ONLY — no step below was executed in F.2. Every privileged
step requires the authorizations listed in
`F2_AUTHORIZATION_REQUIRED_OPERATIONS.md`.

This is the reproducible procedure to move Binder from **NOT VERIFIED** to
**IPC VERIFIED** inside the `marklinux-android` container on the LEOS kernel.

## 0. Prerequisites

| # | Requirement | Current state | Blocker? |
|---|-------------|---------------|----------|
| P1 | Runtime kernel = LEOS `6.6.164-leos-m4.18.9e` with `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y` | LEOS kernel built & 9E-verified in disposable VM; WSL build host runs an unrelated Binder-less kernel | YES — container must run under LEOS, not the WSL distro kernel |
| P2 | `marklinux-android` container startable | STOPPED | needs authorization |
| P3 | Binder preflight (`mai-android-platform::binder`) available | implemented + 11 tests pass | done |
| P4 | `tools/leos-binder-smoke/leos-binder-smoke` binary built for the target arch | exists (9E source); needs rebuild for container rootfs | build step |
| P5 | Decision on container privilege model (privileged now vs F.1 unprivileged target) | privileged | affects mount method |

## 1. Staged procedure

### Stage 1 — Host-side preflight (unprivileged, allowed today)

```bash
# Inside the environment that will host the container, run the detector.
# On the WSL build host this MUST report Unavailable (no Binder kernel).
cargo run -p mai-android-platform --example binder_preflight  # if example added
# or call BinderPreflight::new().run() and print the JSON report
```

**Expected:** `readiness=Unavailable` on the WSL host. This confirms the
detector is honest; it must NOT report success where there is no kernel
support.

**Failure classification:**
- Any non-`Unavailable` verdict on the WSL host ⇒ detector bug, STOP.

### Stage 2 — Start container under LEOS kernel (PRIVILEGED — needs auth)

```bash
lxc-start -n marklinux-android
```

**Expected:** container reaches a shell. Record `uname -r` inside.

**Failure classification:**
- `uname -r` not the LEOS kernel ⇒ wrong runtime; container is still on the
  WSL kernel ⇒ Binder cannot work; STOP until kernel decision made.

### Stage 3 — Mount BinderFS inside container (PRIVILEGED — needs auth)

Privileged-container variant:
```bash
lxc-attach -n marklinux-android -- sh -c \
  'mkdir -p /dev/binderfs && mount -t binder binder /dev/binderfs'
```

Unprivileged (F.1 target) variant: same command; permitted because binderfs
is `FS_USERNS_MOUNT` and the container root is userns root.

**Expected output of next step (discovery):**
```
ls /dev/binderfs
# binder binder-control features hwbinder vndbinder
```

**Failure classification:**
- `mount: unknown filesystem type 'binder'` ⇒ kernel lacks CONFIG_ANDROID_BINDERFS (P1 unmet).
- `mount: permission denied` ⇒ container lacks CAP_SYS_ADMIN (privileged) or
  userns mount blocked by AppArmor (unprivileged) ⇒ profile fix needed, not a
  security weakening.

### Stage 4 — Runtime preflight inside container (unprivileged probe)

```bash
lxc-attach -n marklinux-android -- binder_preflight   # binary from P4
```

**Expected:** `readiness` at least `MountedNoControl`→`ProtocolVerified`;
`kernel_support=Registered`; nodes discovered with runtime-decoded
major/minor.

### Stage 5 — Real IPC verification (the actual gate)

Reuse the 9E smoke test (two-process, one-way transaction + buffer free):

```bash
lxc-attach -n marklinux-android -- /leos-binder-smoke self
```

**Expected (mirrors 9E):**
```
BINDER_SMOKE: VERSION ok protocol=8
BINDER_SMOKE: CONTEXT_MGR ok
BINDER_SMOKE: ENTER_LOOPER ok
BINDER_SMOKE: CLIENT_SENT ok consumed=68/68
BINDER_SMOKE: TRANSACTION ok ... oneway=1
BINDER_SMOKE: BUFFER_FREED ok
BINDER_SMOKE: SELF ok
```

Only after this succeeds may the verdict be recorded as
`BinderReadiness::IpcVerified`. Until then it is **NOT VERIFIED / BLOCKED**.

**Failure classification:**
| Symptom | Class | Action |
|---------|-------|--------|
| `VERSION` fails, errno ENOTTY | wrong node / not a binder device | re-check discovery |
| `CONTEXT_MGR` EBUSY | another context manager already set | only one per device; restart container |
| transaction never delivered | kernel bug or namespace mismatch | capture `dmesg`, escalate |
| `permission denied` opening node | device ownership wrong | check idmap/ownership, do NOT chmod host |

## 2. Cleanup & rollback

- Stop the container: `lxc-stop -n marklinux-android` (authorized separately).
- Unmount binderfs inside container:
  `lxc-attach -n marklinux-android -- umount /dev/binderfs`.
- No host files are created by this plan; nothing on `/etc/subuid`,
  `/etc/subgid`, or LXC config is modified by the verification itself.
- If the container config was temporarily edited to test, restore the
  original file from the backup taken before the edit (see F.1
  least-privilege template note).

## 3. Security implications

- The test creates a Binder context **inside the container's own IPC
  namespace**; it cannot reach host binder contexts.
- `leos-binder-smoke` is a self-contained static binary; it does not need
  Android userspace, libbinder, or SELinux policy.
- No new capabilities beyond what the container already has are requested for
  the smoke test itself; only the mount step (Stage 3) is the privileged
  action.

## 4. What this plan does NOT do

- Does not start Android `system_server`, ART, or `servicemanager` — that is
  M4.18.10.
- Does not install stock Waydroid.
- Does not hardcode device numbers.