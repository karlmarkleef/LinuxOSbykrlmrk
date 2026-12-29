# M4.18.9F.2 — Binder Kernel Audit

**Date:** 2026-12-08
**Mode:** read-only (no mounts, no device creation, no config changes)
**Build host:** WSL distro `MarkLinuxBuildTools`

## 1. Running kernel (WSL build host)

| Check | Result | Evidence |
|-------|--------|----------|
| Running kernel | `6.18.54.1-microsoft-standard-WSL2` | `uname -r` |
| `CONFIG_ANDROID_BINDER_IPC` | **not set** | running kernel config: `# CONFIG_ANDROID_BINDER_IPC is not set` |
| `binder` in `/proc/filesystems` | **absent** | `grep binder /proc/filesystems` → no match |
| `binder_linux` module | **not loaded** | `lsmod` empty for binder; no `/sys/module/binder*` |
| BinderFS mounts | **none** | `grep binder /proc/mounts` → no match |
| Device nodes `/dev/binder*`, `/dev/binderfs` | **absent** | `ls`: no such file or directory |
| Kernel log binder lines | none accessible | `dmesg` empty output for binder |

**Conclusion:** the kernel currently running the build environment provides
**no Binder support at all** — level 1 of the support ladder is not met. This
kernel cannot run the Android container's IPC layer; it is only the build
environment.

## 2. LEOS target kernel (6.6.164-leos-m4.18.9e)

Config file: `kernel/build/m4.18.9d/.config` (used for the 9E build).

| Symbol | Value |
|--------|-------|
| `CONFIG_ANDROID_BINDER_IPC` | `y` |
| `CONFIG_ANDROID_BINDERFS` | `y` |
| `CONFIG_ANDROID_BINDER_DEVICES` | `"binder,hwbinder,vndbinder"` |
| `CONFIG_ANDROID_BINDER_IPC_SELFTEST` | not set |

Kernel source: `kernel/linux-gregkh` at Linux 6.6.164.

### Runtime evidence (M4.18.9E disposable VM, serial-run2.log)

The LEOS kernel **did** provide working Binder at runtime in the 9E VM:

```
M4189E: binder_devices=binder binder-control features hwbinder vndbinder
M4189E_STEP_OK=binderfs_mount
BINDER_SMOKE: VERSION ok protocol=8
BINDER_SMOKE: CONTEXT_MGR ok
BINDER_SMOKE: ENTER_LOOPER ok
BINDER_SMOKE: CLIENT_SENT ok consumed=68/68
BINDER_SMOKE: TRANSACTION ok code=1295266104 oneway=1 data_size=4 sender_pid=0
```

Details in `docs/M4.18/M4.18.9E/BINDER_RUNTIME_RESULTS.md`. That evidence was
collected **inside the disposable VM**, not on the WSL build host and not
inside the `marklinux-android` container.

## 3. Container state

| Check | Result |
|-------|--------|
| `lxc-ls` | `marklinux-android` **STOPPED** (was RUNNING during the 9C audit) |
| Container privilege | privileged (`UNPRIVILEGED false`) |
| Binder mounts in config | all commented out (see `LXC_BINDER_ACCESS_ANALYSIS.md`) |

## 4. Support-level verdicts

| Level | Description | WSL build host | LEOS 6.6.164 kernel |
|-------|-------------|----------------|---------------------|
| 1 | Kernel support compiled | **NO** | **YES** (`=y`) |
| 2 | BinderFS registered | **NO** | **YES** (9E: fs mounted ⇒ registered) |
| 3 | BinderFS mounted | NO | **YES** (9E disposable VM) |
| 4 | Devices created | NO | **YES** (`binder`, `hwbinder`, `vndbinder`, `binder-control`) |
| 5 | Devices accessible | NO | **YES** in VM initramfs; **NOT TESTED in container** |
| 6 | Real Binder IPC verified | NO | **YES** in VM (one-way transaction); **NOT VERIFIED in container** |

The gap F.2 must close: levels 3–6 must be re-established on the kernel that
actually runs LEOS with the container (see
`BINDER_IPC_VERIFICATION_PLAN.md`), and level 5–6 must then be proven
**inside** `marklinux-android`.

## 5. No `.config`-only claims

The LEOS kernel verdicts above rest on 9E serial-log runtime markers, not on
`.config` alone. The WSL host verdict rests on live `/proc` inspection, not on
any config file.