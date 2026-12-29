# M4.18.9F.2 — Binder Device Discovery

## 1. Current device inventory (2026-12-08, read-only)

### WSL build host (`MarkLinuxBuildTools`)

| Path | State |
|------|-------|
| `/dev/binderfs/` | absent (`No such file or directory`) |
| `/dev/binder` | absent |
| `/dev/hwbinder` | absent |
| `/dev/vndbinder` | absent |
| `/proc/filesystems` binder entry | absent |

No Binder devices exist anywhere on the build host, consistent with the
running WSL kernel having no Binder support (`BINDER_KERNEL_AUDIT.md`).

### LEOS 9E disposable VM (historical runtime evidence)

From `docs/M4.18/M4.18.9E/logs/serial-run2.log`:

```
M4189E: binder_devices=binder binder-control features hwbinder vndbinder
BINDER_SMOKE: CTL_ADD ok name=leos-test major=248 minor=4
```

Major 248/minor 4 were **dynamic for that boot** — recorded as evidence only,
never to be reused.

### Container `marklinux-android`

Container is STOPPED. Its config contains only commented-out host bind-mount
lines (`/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder`, `/dev/ashmem`),
none of which is active and all of which reference devices that do not exist
on this host anyway. No Binder devices are visible to the container today.

## 2. Discovery method (implemented)

`android/mai-android-platform/src/binder.rs` (`BinderPreflight`) performs
runtime discovery without privilege:

1. Read `/proc/filesystems` for the `binder` type (level 2).
2. Read `/proc/mounts` for entries whose fstype is `binder` (level 3).
3. Enumerate each mount point with `read_dir`; classify each entry:
   - char device named `binder-control` → control node,
   - other char devices → Binder context devices,
   - regular files (`features`, `stats`) → pseudo-files.
4. Decode major/minor from the node's `st_rdev` at runtime
   (kernel `MAJOR()`/`MINOR()` decoding). No hardcoded numbers.
5. Optionally open each device (`O_RDWR|O_NONBLOCK`, close immediately) and
   issue `BINDER_VERSION` to confirm the driver answers.

The report is JSON-serializable for logging and tooling.

## 3. Which devices are actually required?

Do **not** assume all three configured devices are mandatory. Requirements
follow from the Android userspace that will run (M4.18.10 scope):

| Device | Consumer | Requirement |
|--------|----------|-------------|
| `binder` | `servicemanager`, `system_server`, ART app processes, `libbinder` | **REQUIRED** for any Android userspace |
| `hwbinder` | HIDL HAL services (`hwservicemanager`) | required only if HAL/HIDL services run in the container |
| `vndbinder` | vendor-domain separation | only needed for a split vendor partition model |

The minimal AOSP userspace targeted for M4.18.10 needs `binder` to start
`servicemanager` and `system_server`. `hwbinder` becomes required if the
graphics/HAL path uses HIDL. `vndbinder` is **not** required for the
single-partition container model. The preflight reports whatever exists and
never fails solely because `hwbinder`/`vndbinder` are absent.

## 4. Container-side discovery

Inside the container the same discovery works because the preflight takes a
root prefix (`BinderPreflight::with_root`): pointed at the container rootfs
it inspects the container's view. When executed via `lxc-attach`, the
standard `/` paths apply directly. F.2 does not execute this (container is
stopped and starting it requires authorization); the plan is in
`BINDER_IPC_VERIFICATION_PLAN.md`.