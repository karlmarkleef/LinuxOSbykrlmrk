# M4.18.9F.2 — LXC Binder Access Analysis

**Container:** `marklinux-android` (state **STOPPED** at audit time)
**Config:** `/var/lib/lxc/marklinux-android/config` (read-only inspection)

## 1. Current container configuration (relevant excerpts)

| Setting | Value | Binder relevance |
|---------|-------|------------------|
| Privilege mode | privileged (`lxc.cap.drop` list only; no `lxc.idmap`) | can mount filesystems inside the container; bypasses device cgroup |
| `lxc.apparmor.profile` | `unconfined` | no MAC restriction on mount |
| `lxc.seccomp.profile` | empty | no syscall restriction |
| `lxc.cgroup.devices.allow` | cgroup **v1** syntax | inert on the cgroup v2 host; no device policy is actually enforced |
| `lxc.cgroup.memory.max` / `lxc.cgroup.cpu.max` | v1 keys | inert (effective limits are `max`; confirmed in 9C audit) |
| Binder mount lines | all **commented out** (`/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder`, `/dev/ashmem`) | no Binder access configured; the referenced host nodes do not exist anyway |
| Network | veth on `lxcbr0` | irrelevant to Binder |
| Namespaces | LXC defaults (separate mount/IPC/PID/UTS/net) | each container has its own IPC namespace — the per-container BinderFS isolation mechanism |

## 2. Access models compared

### Model A — bind-mount host Binder nodes (legacy Waydroid style)

The commented-out config lines represent this model. Problems:

- Requires host-side BinderFS mounted with shared devices: the container
  would join the **host's Binder context**, breaking isolation and letting
  container processes talk to any host binder client.
- `/dev/ashmem` does not exist on Linux 6.6 (ashmem removed); that line is
  obsolete and must be dropped, not enabled.
- Device nodes have dynamic major/minor; static bind-mounts are fragile.

**Rejected.** Do not uncomment these lines.

### Model B — per-container BinderFS instance (selected)

The container mounts its own binderfs:

```
mount -t binder binder /dev/binderfs        # inside the container
```

Properties on Linux 6.6 (`BINDERFS_LINUX_6_6_COMPATIBILITY.md`):

- `FS_USERNS_MOUNT`: mountable by userns root — works both for a privileged
  container and (after the F.1 unprivileged migration) for an idmapped
  unprivileged container.
- Instance binds to the container's IPC namespace ⇒ independent context, no
  cross-container or host IPC.
- Devices allocated via `binder-control` inside the container; ownership
  follows the container's uid mapping.

## 3. Can the current (privileged) config support Model B?

On a Binder-capable kernel (LEOS 6.6.164), **yes**:

- privileged container ⇒ `CAP_SYS_ADMIN` present ⇒ `mount -t binder` allowed
  inside its mount namespace;
- AppArmor `unconfined` ⇒ no mount denial;
- separate IPC namespace (LXC default) ⇒ isolated context.

But three constraints block this today:

1. **Wrong kernel**: the container runs on the WSL kernel
   (`6.18.54.1-microsoft-standard-WSL2`, `CONFIG_ANDROID_BINDER_IPC is not
   set`). Binder cannot work there at all (see `BINDER_KERNEL_AUDIT.md`).
   The container must run under the LEOS kernel — i.e. inside the LEOS
   environment, not the WSL build distro.
2. **Container is stopped**; starting it is a privileged operation not
   authorized in F.2.
3. The F.1 target design converts the container to **unprivileged**. Under
   that design, Model B still works (userns mount), but only with the
   fixed `/etc/subuid`/`/etc/subgid` ranges (F.1 proposal) and idmap lines
   (`lxc.idmap`) in place.

## 4. Conflicts between security restrictions and Binder access

| Security measure (F.1 drafts) | Effect on Binder | Resolution |
|-------------------------------|------------------|------------|
| Unprivileged container + idmap | Required for Model B ownership to be container-local; **enables** rather than blocks Binder via `FS_USERNS_MOUNT` | None — compatible |
| seccomp denylist (`marklinux-android.seccomp.conf`) | Does not block `mount` (mount is needed by container init); blocks only module/kexec/bpf-class syscalls | Compatible; `ioctl` on binder devices stays allowed |
| AppArmor `lxc-default` | May deny `mount` inside the container; needs a profile rule allowing `mount fstype=binder` for the container | **Requires profile work** when applying the F.1 template |
| Dropped capabilities | `CAP_SYS_ADMIN` is in the drop list of the F.1 minimal profile; userns mount does not need it inside the userns, so Model B still works unprivileged | Compatible by design |
| Device cgroup (v2) | Binder nodes are created inside the container's own devtmpfs/binderfs, not host `/dev`; no host device access involved | Compatible |

**No security policy is weakened to make Binder work.** The only addition is a
narrow AppArmor allowance for binder mounts, which is inherent to the
feature, not a general loosening.

## 5. Verdict

- Container-side Binder access is achievable with the selected architecture
  without weakening security.
- Prerequisites: LEOS kernel as the runtime kernel, container started, and
  (for the least-privilege target) the F.1 subuid/subgid + idmap fixes.
- Nothing was changed in this milestone; this analysis drives the authorized
  steps listed in `F2_AUTHORIZATION_REQUIRED_OPERATIONS.md`.