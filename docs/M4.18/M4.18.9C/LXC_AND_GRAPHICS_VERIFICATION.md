# M4.18.9C — LXC and Graphics Verification

**Project:** Mark Linux / LEOS
**Host:** WSL2 `MarkLinuxBuildTools` (Debian 13, kernel 6.18.54.1-microsoft-standard-WSL2)
**Container:** `marklinux-android` (Ubuntu 22.04.5, PID 50265, IP `10.0.3.242`)
**Audit date:** 2026-12-07
**Mode:** read-only. No container start/stop/reconfigure, no package
install/remove, no DRM or binder mount, no Weston launch.
**Verdict:** **LXC runtime VERIFIED; Android container readiness FAILED;
graphics integration FAILED/UNVERIFIED.**

---

## 1. LXC Runtime

### 1.1 Version and services

| Item | Observed | Evidence |
|------|----------|----------|
| LXC version | `6.0.4` | `lxc-info --version`; `dpkg -l lxc` → `1:6.0.4-4+deb13u4` |
| `lxc-templates` | `3.0.4.89.gc128b96-1` | `dpkg -l` |
| `bridge-utils` | `1.7.1-4+b1` | `dpkg -l` |
| `lxc-net.service` | `active` | `systemctl is-active lxc-net` |
| `lxc.service` | `active` | `systemctl is-active lxc` |
| `lxc-monitord.service` | `active` | `systemctl is-active lxc-monitord` |
| `lxcfs.service` | `inactive` | `systemctl is-active lxcfs`; package status `rc` |
| `dnsmasq` | running, PID 245 | `pgrep -a dnsmasq` |
| `lxcbr0` | `UP 10.0.3.1/24` + IPv6 | `ip -br addr show lxcbr0` |

The INFRASTRUCTURE report’s `lxcfs.service: active` is false at audit time.
`lxcfs` was removed at 16:23:36 (APT history); the report was written at 16:12
and was not updated.

### 1.2 Container state

| Property | Value |
|----------|-------|
| Name | `marklinux-android` |
| State | `RUNNING` |
| PID | `50265` |
| IPv4 | `10.0.3.242` |
| IPv6 | `fc42:5009:ba4b:5ab0:216:3eff:fe1a:2b3c` |
| Link | `vethL8M6OD` |
| Unprivileged | **`false` (privileged)** |
| Rootfs | `/var/lib/lxc/marklinux-android/rootfs` |
| OS | Ubuntu 22.04.5 LTS (Jammy) |
| Init | `/sbin/init` (systemd) |
| Created/started | 2026-12-07 16:20 (config/rootfs mtime) |

### 1.3 Security posture

| Check | Observed | Implication |
|-------|----------|-------------|
| `UNPRIVILEGED` | `false` | Container runs as privileged; not a security boundary |
| `lxc.apparmor.profile` | `unconfined` | No AppArmor confinement |
| `lxc.seccomp.profile` | empty | No seccomp filter |
| `NoNewPrivs` | `0` | No no-new-privileges protection |
| `Seccomp` / `Seccomp_filters` | `0` / `0` | No seccomp |
| `CapEff` | `000001fcfdfcffff` | 36 capabilities, including `sys_admin`, `sys_ptrace`, `sys_boot`, `sys_resource`, `bpf`, `perfmon`, `syslog` |
| Dropped capabilities | `mac_admin mac_override sys_time sys_module sys_rawio` | Only 5 dropped |
| `/etc/lxc/lxc-usernet` | absent | No unprivileged network allocation |
| cgroup path | `0::/lxc.payload.marklinux-android/init.scope` | cgroup v2 |

The container is effectively root-capable on the host kernel minus five
capabilities. It is suitable for build/provisioning experiments, not for
running untrusted Android apps.

### 1.4 Cgroup limits are not applied

The container config contains:

```
lxc.cgroup.memory.max = 4G
lxc.cgroup.cpu.max = "200000 100000"
```

Observed cgroup v2 values:

| File | Value |
|------|-------|
| `/sys/fs/cgroup/lxc.payload.marklinux-android/memory.max` | `max` |
| `/sys/fs/cgroup/lxc.payload.marklinux-android/memory.current` | `32,677,888` bytes |
| `/sys/fs/cgroup/lxc.payload.marklinux-android/cpu.max` | `max 100000` |
| `/sys/fs/cgroup/lxc.payload.marklinux-android/pids.max` | `max` |

The intended 4 GiB memory limit and 2-CPU quota are **not in effect**. The
config uses cgroup v1-style keys (`lxc.cgroup.*`) on a cgroup v2 host. The
correct namespace is `lxc.cgroup2.*` (for example,
`lxc.cgroup2.memory.max = 4G`). The container currently has unbounded memory,
CPU quota, and PID usage.

### 1.5 Network

| Check | Result |
|-------|--------|
| Bridge | `lxcbr0`, `10.0.3.1/24`, IPv6 `fc42:5009:ba4b:5ab0::1/64` |
| DHCP range | `10.0.3.2–10.0.3.254` |
| Container IP | `10.0.3.242` |
| IPv6 | `fc42:5009:ba4b:5ab0:216:3eff:fe1a:2b3c` |
| DNS/DHCP | `dnsmasq` PID 245, `--listen-address 10.0.3.1` |
| Container traffic | TX 7.64 KiB, RX 6.65 KiB |

The network path is real and working. It is not, by itself, Android
connectivity: the container has no Android network stack or services.

---

## 2. Graphics — Host

| Check | Result |
|-------|--------|
| `/dev/dri/card0` | present, `226:0`, driver **`faux_driver`** |
| `/dev/dri/renderD128` | present, `226:128` |
| DRM driver | WSL virtual `faux_driver`; no real GPU |
| WSLg socket | `/mnt/wslg/runtime-dir/wayland-0`; `/run/user/0/wayland-0` symlink |
| `WAYLAND_DISPLAY` | `wayland-0` |
| `XDG_RUNTIME_DIR` | `/run/user/0` |
| Weston | **14.0.2 installed, not running** (`pgrep weston` empty) |
| Hyprland | **not running** (`pgrep Hyprland` empty) |

The host can expose a Wayland socket through WSLg, but the DRM device is a
virtual `faux_driver`, not a render-capable GPU. Weston is installed but not
launched. There is no Hyprland compositor in this WSL build host.

---

## 3. Graphics — Container

| Check | Result |
|-------|--------|
| `/dev/dri` in container | **absent** |
| `/dev/dri/card0` | absent |
| `/dev/dri/renderD128` | absent |
| `/run/user/0` | **absent** |
| Wayland socket | **absent** |
| Weston process | **none** |
| `weston` package | `9.0.0-4ubuntu1` |
| `libweston-9-0` | `9.0.0-4ubuntu1` |
| `libgbm1` | `23.2.1-1ubuntu3.1~22.04.4` |
| `libdrm2` | `2.4.113-2~ubuntu0.22.04.1` |
| `libwayland-server0` / `client0` | `1.20.0-1ubuntu0.1` |
| `libegl1` / `libgles2` | `1.4.0-1` |

The container has the **libraries** but not the **devices or display
session**. This is “installed,” not “integrated.”

### 3.1 Why `/dev/dri` is missing

The LXC config contains:

```
lxc.cgroup.devices.allow = c 226:* rwm
lxc.mount.entry = /dev/dri dev/dri none bind,optional 0 0
```

Two problems:

1. The mount entry lacks `create=dir`. LXC does not create the `dev/dri`
   target directory, so the bind mount has no target and is skipped because
   `optional` is set.
2. The `lxc.cgroup.devices.allow` line is cgroup v1 device-controller syntax.
   On this cgroup v2 host, the effective limits are `max` (see §1.4), so the
   device-allow line cannot be assumed to enforce anything.

Even if the mount were fixed, the host’s `card0` is `faux_driver`, so a real
GBM/EGL render path would still be unavailable.

### 3.2 Binder mounts

The Binder/ashmem mount entries are **commented out**:

```
# lxc.mount.entry = /dev/binder dev/binder none bind,create=file,optional 0 0
# lxc.mount.entry = /dev/hwbinder dev/hwbinder none bind,create=file,optional 0 0
# lxc.mount.entry = /dev/vndbinder dev/vndbinder none bind,create=file,optional 0 0
# lxc.mount.entry = /dev/ashmem dev/ashmem none bind,create=file,optional 0 0
```

No Binder nodes exist in the container, and the `/dev/ashmem` line is obsolete
(see `BINDER_READINESS_AUDIT.md`).

---

## 4. Version Contradictions in the 9B Reports

| Report | Claim | Actual |
|--------|-------|--------|
| `INFRASTRUCTURE_PROVISIONING_RESULTS.md` | Weston v14.0.2 | Host 14.0.2 — **correct** |
| `ANDROID_RUNTIME_STARTUP_RESULTS.md` | “Weston (Host) v9.0.0” | Host 14.0.2; 9.0.0 is the **container** version — **false** |
| `IMPLEMENTATION_READINESS.md` | “Weston v9.0.0 (host + container)” | Host 14.0.2; container 9.0.0 — **false** |
| `INFRASTRUCTURE_PROVISIONING_RESULTS.md` | `lxcfs.service: active` | `inactive`, package removed — **false at audit time** |
| `ANDROID_RUNTIME_STARTUP_RESULTS.md` | “Container graphics configured” | Libraries only; no `/dev/dri`, no Wayland, no Weston — **false as readiness** |
| `ANDROID_RUNTIME_STARTUP_RESULTS.md` | 35 AOSP modules | 39 repos — **false** |
| `IMPLEMENTATION_READINESS.md` | 35 AOSP modules | 39 repos — **false** |

The reports conflate the host and container Weston installations and treat
package presence as integration.

---

## 5. Is Weston Integrated with LEOS?

**No.** Evidence:

- Weston is **not running** on the host or in the container.
- The container has no Wayland socket and no `/run/user/0`.
- The host has a WSLg Wayland socket, but no Weston and no Hyprland process.
- The LEOS target desktop (Hyprland) is not present/running in this WSL build
  environment.
- The MAI graphics bridge code can import DMA-BUFs and submit Wayland surfaces,
  but its tests use mock surfaces; no real Android SurfaceFlinger/Gralloc
  output exists.
- The designed “SurfaceFlinger → GBM → DMA-BUF → vsock → MAI → Wayland →
  Hyprland” path has no runtime execution, and the vsock segment is
  architecturally wrong for LXC (containers share the kernel; use Unix sockets
  with `SCM_RIGHTS` or shared device nodes).

Weston is therefore **installed, not integrated**.

---

## 6. Verdict

| Question | Verdict |
|----------|---------|
| Is LXC installed and running? | **YES — VERIFIED** |
| Is the container network working? | **YES — VERIFIED** |
| Is the container privileged? | **YES — `UNPRIVILEGED false`** |
| Is AppArmor/seccomp confinement active? | **NO** |
| Are cgroup memory/CPU limits effective? | **NO** (`max`) |
| Does the container have `/dev/dri`? | **NO** |
| Does the container have a Wayland socket? | **NO** |
| Is Weston running? | **NO** |
| Is Weston integrated with LEOS/Hyprland? | **NO** |
| Is graphics ready for per-app Android integration? | **NO — FAILED/UNVERIFIED** |
| Is the container Android-ready? | **NO — FAILED** |

**Overall:** LXC infrastructure is **VERIFIED**; Android container and graphics
readiness are **FAILED**. The container is a useful privileged build sandbox,
not a secure Android runtime.

---

## 7. Required Fixes

1. Recreate the container as **unprivileged** with:
   - `lxc.apparmor.profile` set to a confined profile (not `unconfined`);
   - a seccomp policy (not empty);
   - `NoNewPrivs=1`;
   - a reduced capability set.
2. Replace `lxc.cgroup.*` with `lxc.cgroup2.*` and verify
   `memory.max`, `cpu.max`, and `pids.max` inside the cgroup.
3. Fix the DRM mount:
   ```
   lxc.mount.entry = /dev/dri dev/dri none bind,optional,create=dir 0 0
   ```
   and provide a real DRM device (not `faux_driver`) for rendering tests.
4. Start a compositor (Weston headless or a real Hyprland session) and verify a
   Wayland socket inside the container.
5. Add Binder mounts only after binderfs is mounted on the host; use
   directory-based binderfs and `create=dir`.
6. Replace the vsock graphics/audio/input design with a container-appropriate
   transport (Unix sockets + `SCM_RIGHTS`, shared memory, PipeWire/uinput).
7. Restore `lxcfs` or document its removal and verify container restart.

---

*End of LXC and graphics verification.*
