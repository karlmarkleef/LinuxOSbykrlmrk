# M4.18.9F.2 — BinderFS Compatibility on Linux 6.6

**Source of truth:** `kernel/linux-gregkh` (Linux 6.6.164), files
`drivers/android/binderfs.c` and `include/uapi/linux/android/binderfs.h`.
Nothing in this document is inferred from Android userspace behavior; it is
the kernel-side interface the container must target.

## 1. Filesystem type

| Property | Value | Evidence |
|----------|-------|----------|
| Registered name | `"binder"` | `binder_fs_type.name = "binder"` (`binderfs.c:790-796`) |
| Mount command | `mount -t binder binder <target>` | name above |
| Flags | `FS_USERNS_MOUNT` | `binderfs.c:794` — mountable by userns root |
| Superblock flags | `SB_I_NOEXEC` set, `SB_I_NODEV` cleared | `binderfs_fill_super` |
| Magic | `BINDERFS_SUPER_MAGIC` | same function |
| Parameters | `max` (u32, device count limit), `stats` (enum) | `binderfs_fs_parameters` (`binderfs.c:69-72`) |

`FS_USERNS_MOUNT` is the key container property: a process that is root in a
user namespace can mount binderfs inside that namespace, which is what makes
per-container Binder instances possible without host-side mounts.

## 2. Mount-time device creation

At mount, `binderfs_fill_super`:

1. creates the `binder-control` node (idempotent per mount),
2. creates one device per entry of `CONFIG_ANDROID_BINDER_DEVICES`
   (comma-separated), here `binder,hwbinder,vndbinder`,
3. creates the `features` pseudo-file (and `stats` tree when
   `stats=global`).

Devices created via `CONFIG_ANDROID_BINDER_DEVICES` are therefore
**defaults, not requirements**: `BINDER_CTL_ADD` can create any named device
later, and a userspace that only needs one context can operate with one.

## 3. Device creation interface

From `include/uapi/linux/android/binderfs.h`:

```c
#define BINDERFS_MAX_NAME 255

struct binderfs_device {
    char name[BINDERFS_MAX_NAME + 1];
    __u32 major;
    __u32 minor;
};

#define BINDER_CTL_ADD _IOWR('b', 1, struct binderfs_device)
```

- All requests go through the `binder-control` node of that specific mount.
- The kernel returns the allocated major/minor in the struct; these are
  **dynamic per boot** (`alloc_chrdev_region` in `init_binderfs`) and must
  never be hardcoded.
- Device removal is `unlink()` of the node.

## 4. Ownership and permissions

- Node ownership uses the mount's user namespace:
  `info->root_uid/root_gid = make_kgid/kuid(sb->s_user_ns, 0)`, falling back
  to global root when the mapping is invalid (`binderfs_fill_super`).
- In an unprivileged container with a proper idmap, binderfs nodes are owned
  by the container's mapped root, so Android processes inside the container
  can open them without host permission changes.
- The `features` file exposes the driver feature set (read by the F.2
  preflight for discovery).

## 5. Context and namespace requirements

- Each binderfs instance binds to the IPC namespace of the mounting task
  (`info->ipc_ns = get_ipc_ns(current->nsproxy->ipc_ns)`). Two containers in
  different IPC namespaces get **independent Binder contexts** — no
  cross-container IPC, no shared context manager.
- One context manager per device (`BINDER_SET_CONTEXT_MGR`); 9E verified this
  works with protocol version 8.
- `unshare -i` before mount is the minimal way to get isolation; LXC already
  gives each container its own IPC namespace by default.

## 6. Kernel configuration requirements

| Symbol | Required | Notes |
|--------|----------|-------|
| `CONFIG_ANDROID_BINDER_IPC=y` | yes | driver core |
| `CONFIG_ANDROID_BINDERFS=y` | yes | needed for the container model; the legacy fixed-node model is deprecated for our use case |
| `CONFIG_ANDROID_BINDER_DEVICES` | optional | only controls mount-time defaults |
| `CONFIG_ANDROID_BINDER_IPC_SELFTEST` | no | build-time selftest; not set in the LEOS config |

`CONFIG_ASHMEM` and `CONFIG_FS_BINDER` do not exist in Linux 6.6 (confirmed
in the 9C audit); ashmem's role is served by `memfd_create`.

## 7. Verdict

The Linux 6.6 BinderFS interface fully supports the planned architecture:
per-container mount via `FS_USERNS_MOUNT`, dynamic device allocation,
IPC-namespace isolation. No hardcoding of major/minor or fixed device paths
is required; the MAI preflight (see `MAI_BINDER_PREFLIGHT_IMPLEMENTATION.md`)
discovers everything at runtime.