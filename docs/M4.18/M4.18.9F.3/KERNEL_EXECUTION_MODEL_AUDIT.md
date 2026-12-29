# M4.18.9F.3 — Kernel Execution Model Audit

**Date:** 2026-12-08
**Scope:** read-only audit. No container was started or stopped, no BinderFS was
mounted, no device node was created, no package was installed, and no host or
WSL configuration was changed.

**Question:** which kernel actually executes the `marklinux-android` LXC
container, and does that kernel provide the Binder support the Android runtime
requires?

---

## 1. Method

The audit used only read-only commands and source inspection:

| Evidence source | What was read |
|-----------------|---------------|
| WSL runtime | `uname -r`, `/proc/config.gz`, `/proc/filesystems`, `/proc/devices`, `/proc/misc`, `/proc/mounts`, `/sys/fs/cgroup`, AppArmor sysfs parameter |
| LXC runtime | `lxc-info -n marklinux-android`, `lxc-start --version`, `/var/lib/lxc/marklinux-android/config`, `/usr/share/lxc/config/common.conf`, LXC 6 man page |
| LEOS kernel build | `kernel/build/m4.18.9e/config.build`, `bzImage`, `System.map`, `kernel.release` |
| LEOS kernel source | `kernel/linux-gregkh` (`drivers/android/binder.c`, `drivers/android/binderfs.c`, `drivers/android/Kconfig`) |
| LEOS live root | `airootfs.sfs` metadata, file list, `/etc/subuid`, `/etc/subgid`, `/etc/os-release` |
| Container rootfs | `du`, `os-release`, top-level layout, Android binary/APK/ART search |
| 9E runtime evidence | `MAI/VMs/m4189e-binder-test/serial-run2.log`, `docs/M4.18/M4.18.9E/NAMESPACE_AND_CGROUP_RESULTS.md` |

No conclusion below is based on a prior report alone; each is tied to an
observed output or to inspected kernel source.

---

## 2. Observed kernel inventory

### 2.1 WSL build host

| Item | Observed value |
|------|----------------|
| Kernel release | `6.18.54.1-microsoft-standard-WSL2` |
| `CONFIG_ANDROID_BINDER_IPC` | `# CONFIG_ANDROID_BINDER_IPC is not set` |
| Binder filesystem (`/proc/filesystems`) | absent |
| Binder character devices (`/proc/devices`, `/proc/misc`) | absent |
| Binder mounts (`/proc/mounts`) | absent |
| Binder module | not present |
| cgroup filesystem | `cgroup2fs` |
| cgroup controllers | `cpuset cpu io memory hugetlb pids rdma` |
| AppArmor compiled | `CONFIG_SECURITY_APPARMOR=y` |
| AppArmor enabled at runtime | `N` (`/sys/module/apparmor/parameters/enabled`) |
| BPF syscall / cgroup BPF | `CONFIG_BPF_SYSCALL=y`, `CONFIG_CGROUP_BPF=y` |
| User / IPC namespaces | `CONFIG_USER_NS=y`, `CONFIG_IPC_NS=y` |

**Observed fact:** the WSL kernel cannot provide Binder. It has no driver, no
BinderFS registration, no mounts, no devices and no module. Because the kernel
is Microsoft's WSL2 kernel, Binder cannot be added by loading an in-tree module.

**Observed fact:** WSL has BPF and cgroup-v2 device-controller capability, but
AppArmor is disabled at runtime (`enabled=N`) even though it is compiled. This
means WSL is **not** a valid validation environment for either Binder or
AppArmor confinement.

### 2.2 `marklinux-android` LXC container

| Item | Observed value |
|------|----------------|
| Name | `marklinux-android` |
| State | `STOPPED` |
| LXC version on the build host | `6.0.4` |
| Rootfs | `/var/lib/lxc/marklinux-android/rootfs` |
| Rootfs distro | Ubuntu 22.04.5 LTS |
| Rootfs size | 1.1 GiB |
| Privileged | yes (no `lxc.idmap`; config includes privileged defaults) |
| AppArmor profile | `unconfined` |
| Seccomp profile | empty (`lxc.seccomp.profile =`) |
| Cgroup keys | `lxc.cgroup.memory.max`, `lxc.cgroup.cpu.max`, `lxc.cgroup.devices.*` (cgroup-v1 form) |
| LXC `common.conf` | included (`lxc.include = /usr/share/lxc/config/common.conf`, line 5) |
| Graphics | `/dev/dri` bind mount (optional) |
| Android userspace | absent |

**Observed fact:** the rootfs contains a bare Ubuntu 22.04.5 userland. There is
no `/system`, no Android `am`, `app_process`, `servicemanager` or
`surfaceflinger`, no ART/Binder libraries, and no APKs. Binder devices alone
would not make this rootfs an Android runtime.

**Conclusion:** an LXC container does not contain or boot its own kernel. The
container executes on the kernel of the host that runs `lxc-start`. In the
current environment that host is the WSL distribution, so the container sees
the WSL kernel (`6.18.54.1-microsoft-standard-WSL2`) and therefore has no
Binder support. This is independent of the container configuration.

### 2.3 LEOS kernel

| Item | Observed value |
|------|----------------|
| Kernel release | `6.6.164-leos-m4.18.9e` (`kernel.release`, `docs/M4.18/M4.18.9E` runtime log) |
| `bzImage` | `kernel/build/m4.18.9e/bzImage`, 13,739,008 bytes |
| Config | `kernel/build/m4.18.9e/config.build`, 141,857 bytes, 2026-12-07 21:18 |
| `CONFIG_ANDROID_BINDER_IPC` | `y` (line 4247) |
| `CONFIG_ANDROID_BINDERFS` | `y` (line 4248) |
| `CONFIG_ANDROID_BINDER_DEVICES` | `"binder,hwbinder,vndbinder"` (line 4249) |
| `CONFIG_IPC_NS` | `y` (line 207) |
| `CONFIG_USER_NS` | `y` (line 208) |
| `CONFIG_SECCOMP` / `CONFIG_SECCOMP_FILTER` | `y` / `y` (lines 732–733) |
| `CONFIG_SECURITY` | `y` (line 4532) |
| `CONFIG_SECURITY_SELINUX` | `y` (line 4542) |
| `CONFIG_SECURITY_APPARMOR` | **not set** (line 4551) |
| `CONFIG_BPF` | `y` (line 109) |
| `CONFIG_BPF_SYSCALL` | **not set** (line 116) |
| `CONFIG_BPF_JIT` | **not set** (line 117) |
| `CONFIG_CGROUP_DEVICE` | `y` (line 198; this is the legacy cgroup-v1 controller) |
| `CONFIG_CGROUP_BPF` | absent from the config |
| `CONFIG_MEMCG` | `y` (line 183) |
| `CONFIG_CGROUP_SCHED` | `y` (line 187) |

**Observed fact:** the LEOS kernel has real Binder and BinderFS support, but it
lacks two features the target security model wants:

- `CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF`: required by LXC 6 for the unified
  cgroup-v2 eBPF device controller.
- `CONFIG_SECURITY_APPARMOR`: required to load and enforce AppArmor profiles.

SELinux is compiled in, but LEOS does not ship an SELinux policy; it is not a
drop-in replacement for AppArmor.

### 2.4 LEOS runtime evidence (9E disposable VM)

The 9E serial log (`MAI/VMs/m4189e-binder-test/serial-run2.log`) records:

```text
M4189E: binder_devices=binder binder-control features hwbinder vndbinder
M4189E_STEP_OK=binderfs_mount
BINDER_SMOKE: VERSION ok protocol=8
BINDER_SMOKE: CONTEXT_MGR ok
BINDER_SMOKE: ENTER_LOOPER ok
BINDER_SMOKE: CLIENT_SENT ok consumed=68/68
BINDER_SMOKE: TRANSACTION ok code=1295266104 oneway=1 data_size=4 sender_pid=0
BINDER_SMOKE: BUFFER_FREED ok
BINDER_SMOKE: CTL_ADD ok name=leos-test major=248 minor=4
BINDER_SMOKE: CTL_REMOVE ok name=leos-test
BINDER_SMOKE: SELF ok
M4189E_STEP_OK=binder_ipc
M4189E_STEP_OK=binder_namespace
M4189E_RESULT=PASS
```

The companion namespace report records a second BinderFS mounted inside a new
IPC namespace:

```sh
unshare -i sh -c 'mkdir -p /tmp/bfs2 && mount -t binder binder /tmp/bfs2 \
                  && ls /tmp/bfs2 | grep -q binder-control'
```

with `M4189E_STEP_OK=binder_namespace`.

**Observed fact:** on the LEOS kernel, BinderFS mounts, Binder protocol 8 is
available, a real one-way transaction succeeds, and a second BinderFS instance
can be mounted in a separate IPC namespace. The dynamic character major
allocated in that boot was `248`.

**Important limitation:** this proves the **kernel** behavior in a disposable
VM. It does not prove that LXC can start a container, mount BinderFS inside it,
open the devices under the container's security policy, or run Android IPC.
Those remain `NOT VERIFIED`.

---

## 3. How the execution model determines Binder availability

The chain is:

```text
firmware/VM
  -> kernel (one per host; shared by all LXC containers)
     -> LXC container (mount/user/pid/net/ipc namespaces, cgroup)
        -> Android userspace (servicemanager, libbinder, ART, apps)
```

The container rootfs supplies userspace, not a kernel. Therefore:

| Environment | Kernel | Binder available? | Consequence |
|-------------|--------|-------------------|-------------|
| WSL + `marklinux-android` | `6.18.54.1-microsoft-standard-WSL2` | **No** | Starting the container here cannot test Binder. A WSL-side mount attempt will fail because the `binder` filesystem type is not registered. |
| LEOS + LXC container | `6.6.164-leos-m4.18.9e` | **Kernel yes** | Per-container BinderFS is technically possible; container-level IPC still needs an authorized test. |
| Dedicated Android VM | guest kernel chosen by the VM | **Yes, if configured** | Technically possible, but rejected as the product architecture (see comparison report). |

**Conclusion:** the current `marklinux-android` container in WSL is a valid
LXC/security test object, but it is **not** a valid Binder test object. Any
claim that the container "has Binder" while it runs on the WSL kernel would be
false.

---

## 4. LEOS userspace and packaging gap

The LEOS 9E live root (`airootfs.sfs`, 2,078,416,715 bytes, xz SquashFS) was
inspected read-only:

| Item | Observed |
|------|----------|
| Distro identity | `Mark Linux 0.0.3_dev`, `ID_LIKE=arch` |
| LXC binaries/packages | **none** (`lxc` path count = 0) |
| LXC systemd units | none |
| libseccomp | present (`libseccomp.so.2.6.2`) |
| `/etc/subuid` | `mark:100000:65536` |
| `/etc/subgid` | `mark:100000:65536` |
| Live media model | SquashFS live root; the 9E ISO uses a small writable cowspace |

**Observed fact:** LEOS currently ships no LXC runtime. The container that
exists under `/var/lib/lxc` belongs to the WSL build environment, not to LEOS.

**Conclusion:** Option A (LXC inside LEOS) requires, at minimum:

1. LXC userspace and its runtime dependencies packaged into LEOS.
2. A persistent writable location for the container rootfs and Android data;
   the live ISO's ephemeral cowspace is not a product data store.
3. systemd integration (`lxc.service`, `lxc-net` or an equivalent MAI-managed
   lifecycle) and a policy for container autostart.
4. An authorized test vehicle that can run LXC on the LEOS kernel **before**
   claiming container readiness.

These are deployment tasks, not F.3 actions.

---

## 5. Kernel-configuration consequences for the security plan

### 5.1 Binder needs

The 9E kernel satisfies the Binder prerequisites:

- driver + BinderFS built in (`CONFIG_ANDROID_BINDER_IPC=y`,
  `CONFIG_ANDROID_BINDERFS=y`),
- IPC and user namespaces enabled,
- BinderFS is `FS_USERNS_MOUNT`, so a user-namespace root can mount it,
- devices are allocated dynamically; the major is not fixed by the config.

`CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"` is **not** what
creates the devices when BinderFS is enabled. In `binder.c`, the legacy
`init_binder_device()` path is guarded by
`!IS_ENABLED(CONFIG_ANDROID_BINDERFS)`; `init_binderfs()` is called
unconditionally. With BinderFS enabled, legacy `/dev/binder` nodes are not
created by the driver; devices are created through `binder-control`.

### 5.2 Device-policy needs

LXC 6's unified cgroup device controller is an eBPF program
(`BPF_PROG_TYPE_CGROUP_DEVICE`, per the LXC 6 man page). It requires
`CONFIG_BPF_SYSCALL` and `CONFIG_CGROUP_BPF`. The 9E kernel has neither.
`CONFIG_CGROUP_DEVICE=y` is the legacy cgroup-v1 controller and does not
provide the cgroup-v2 eBPF path.

**Conclusion:** on the 9E kernel, `lxc.cgroup2.devices.allow/deny` cannot be
enforced at all. The existing `lxc.cgroup.devices.*` lines in the container
config are also inert because the host uses a unified cgroup2 hierarchy; the
LXC 6 `lxc.container.conf(5)` man page states that LXC ignores `lxc.cgroup.*`
settings on systems that only use the unified hierarchy.

"Privileged" must not be used as the explanation for the device posture. A
privileged LXC container has no user namespace, but it is not automatically
exempt from the cgroup device controller: on a BPF-capable kernel, LXC can
apply a cgroup2 eBPF allowlist to a privileged container too. Two separate
facts apply here:

1. On the 9E LEOS kernel, no cgroup2 device allowlist can be enforced because
   `CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF` are missing.
2. On the WSL host, BPF/cgroup2 support exists, so `common.conf`'s
   `lxc.cgroup2.devices.*` rules could be applied even to this privileged
   container. Whether they actually are has **not** been measured; the
   container-specific `lxc.cgroup.devices.*` keys are cgroup-v1-only and
   contribute nothing on the cgroup2 host.

The current configuration therefore lacks a verified device allowlist and is
not a least-privilege posture. The effective policy must be measured in the
authorized runtime test (for example, a negative open of a disallowed device),
not inferred from the privileged flag.

**Correction note:** the earlier F.2 analysis
(`M4.18.9F.2/LXC_BINDER_ACCESS_ANALYSIS.md`) described privileged mode as
"bypassing the device cgroup." F.3 supersedes that statement for the reasons
above: privileged mode removes user-namespace isolation but is not, by itself,
a device-cgroup exemption.

**Recommendation:** before B4 claims cgroup device policy, add
`CONFIG_BPF_SYSCALL=y` and `CONFIG_CGROUP_BPF=y` (and required dependencies) to
a new kernel build and re-run the 9E gate. Do not apply ineffective rules and
describe them as security.

### 5.3 LSM needs

`CONFIG_SECURITY_APPARMOR` is not set in the 9E kernel. WSL has AppArmor
compiled but disabled at runtime (`enabled=N`). Therefore no currently
available environment enforces an AppArmor LXC profile. The container's
`lxc.apparmor.profile = unconfined` is the only workable setting on 9E.

**Conclusion:** AppArmor confinement is **BLOCKED** until a kernel with
AppArmor support is built and booted, with an AppArmor userspace/profile set.
SELinux being compiled in does not close this gap; there is no LEOS SELinux
policy.

### 5.4 Seccomp and resource limits

`CONFIG_SECCOMP=y` and `CONFIG_SECCOMP_FILTER=y` are present. LXC 6 can apply
a seccomp profile on this kernel. Memory/CPU cgroup2 limits are available
(`CONFIG_MEMCG=y`, `CONFIG_CGROUP_SCHED=y`), but the container's current
`lxc.cgroup.memory.max` / `lxc.cgroup.cpu.max` keys use the cgroup-v1 prefix;
on a cgroup2 host they do not configure the unified controllers. The cgroup2
keys must be used in the target config.

---

## 6. Readiness states

| Layer | State | Evidence |
|-------|-------|----------|
| WSL kernel Binder support | **ABSENT (verified)** | config + `/proc` inspection |
| LEOS kernel Binder support | **PRESENT (verified in 9E VM)** | boot log + smoke test |
| LEOS per-IPC-namespace BinderFS | **VERIFIED (9E VM)** | `binder_namespace` step |
| LXC in LEOS | **ABSENT (verified)** | live SquashFS file list |
| Container running on LEOS kernel | **NOT VERIFIED** | never started there |
| BinderFS inside the container | **NOT VERIFIED** | no authorized mount |
| Binder IPC inside the container | **NOT VERIFIED** | no authorized test |
| Unprivileged container | **NOT CONFIGURED** | no `lxc.idmap`; privileged config |
| Seccomp profile | **NOT CONFIGURED** | empty profile |
| AppArmor profile | **IMPOSSIBLE on 9E kernel** | `CONFIG_SECURITY_APPARMOR` not set |
| cgroup2 device policy | **IMPOSSIBLE on 9E kernel** | `CONFIG_BPF_SYSCALL`/`CONFIG_CGROUP_BPF` not set |
| Android userspace | **ABSENT** | bare Ubuntu rootfs |
| Persistent LEOS container storage | **NOT DESIGNED** | live ISO is ephemeral |

---

## 7. Verdict

1. **The container's kernel is the host kernel.** In WSL that kernel has no
   Binder, so the current container can never pass a Binder test there.
2. **The LEOS 6.6.164 kernel is Binder-capable** and per-IPC-namespace BinderFS
   was proven in the 9E disposable VM.
3. **LEOS does not yet ship LXC**, and the live ISO is ephemeral. Option A
   therefore requires packaging and persistent-storage work before a container
   can run in the product environment.
4. **The 9E kernel is not sufficient for the full security target**: it lacks
   AppArmor and the cgroup-v2 eBPF device controller. A kernel rebuild is a
   prerequisite for B4, not a configuration-only fix.
5. **Container-level Binder IPC remains NOT VERIFIED.** No claim beyond the
   kernel-level 9E evidence is made.

**Audit status: COMPLETE (read-only).** The runtime gate remains closed pending
authorization.

## Independent Evidence Reconciliation Addendum — 2026-12-09

This addendum distinguishes artifacts present in the repository from live
observations recorded by the prior audit. No WSL distribution or container was
started, and no privileged or infrastructure operation was performed in this
review.

| Claim | Reconciled classification | Available evidence / limit |
|---|---|---|
| LEOS 9E kernel has Binder and BinderFS enabled | **VERIFIED (saved artifacts)** | `kernel/build/m4.18.9e/config.build` records both options as `y`. This is a saved build config, not a query of a currently running kernel. |
| BinderFS, protocol 8, Binder transaction, and second IPC namespace succeeded | **VERIFIED (disposable VM only)** | `docs/M4.18/M4.18.9E/logs/serial-run2.log` records `binderfs_mount`, protocol 8, `binder_ipc`, `binder_namespace`, and `M4189E_RESULT=PASS`; `NAMESPACE_AND_CGROUP_RESULTS.md` records the namespace test. This is not LXC or Android-container evidence. |
| An LXC container uses the kernel of the system running its LXC host process | **INFERRED / architecture rule** | A container does not boot an independent kernel. The rule alone does not establish which environment currently hosts this particular container. |
| WSL kernel release/configuration lacks Binder; current container is hosted in WSL | **REPORTED** | The original audit records live `uname` and procfs observations, but this repository does not contain their raw output. The live observation was not repeated here because doing so could start WSL. |
| Current LXC state/configuration, LEOS live-root package inventory, and container rootfs contents | **REPORTED** | These are recorded in the original F3 audit, but raw command output/inventory is not retained with the seven F3 reports, so they were not independently reproduced. |
| Option A — LXC inside LEOS with per-container BinderFS | **RECOMMENDED / selected at design level** | Supported by LEOS VM Binder evidence and isolation goals, but deployment readiness depends on missing LXC packaging, persistence, security policy, and container-level testing. |
| Binder IPC inside Android LXC | **NOT VERIFIED** | No qualifying container-level test artifact exists. |

References in the original report to live WSL/LXC/SquashFS observations describe
what the prior agent recorded; they are not independently verified by this
reconciliation. Option A remains a design recommendation, not deployment
approval or proof of runtime readiness.
