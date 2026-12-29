# android/security

## Purpose

Defines the **security policy** for the Mark Android Subsystem. Controls
filesystem isolation, network access modes, device access, and permission
defaults for Android apps running in the LXC container. Ensures Android apps
cannot access sensitive host system resources.

## Status

**M4.18.9F — DRAFT artifacts produced** (2026-12-08)

All files below are drafts for the read-only audit phase. None has been
applied to the live container. Applying them requires explicit authorization
for privileged container operations.

## Components

| File | Description | Status |
|------|-------------|--------|
| `marklinux-android.seccomp.conf` | LXC seccomp profile v2 (denylist, syscall names) | DRAFT |
| `marklinux-android-lxc-config.template` | Least-privilege LXC container config | DRAFT |
| `UID_GID_MAPPING_PROPOSAL.md` | Non-overlapping subuid/subgid mapping proposal | DRAFT |
| `DEVICE_ACCESS_POLICY.md` | BinderFS / DRM / Wayland device access policy | DRAFT |
| `sandbox-policy.toml` | Sandbox security policy definition | *(planned)* |
| `apparmor-waydroid.conf` | AppArmor profile for the container | *(planned)* |

## Upstream

- **LXC 6.0.4** — container isolation (Linux Containers)
- **libseccomp** — seccomp BPF filter generation (Rust crate `libseccomp 0.3.0`)
- **AppArmor** — Mandatory Access Control
- **Waydroid** — reference architecture (not installed; we use custom LXC config)

## Security Model

| Area | Policy |
|------|--------|
| Container type | Unprivileged (uid/gid mapped) |
| Seccomp | Denylist profile (see `marklinux-android.seccomp.conf`) |
| Capabilities | Dropped to minimal Android set |
| AppArmor | `lxc-default` (not `unconfined`) |
| No new privileges | Enforced (`lxc.no_new_privs = 1`) |
| Cgroup limits | `lxc.cgroup2.*` (memory 4G, CPU 2 cores, pids 512) |
| BinderFS | Per-container instance (isolated IPC namespace) |
| DRM/GPU | Render node only (`renderD128`), no DRM master |
| Wayland | Socket bind-mount with SO_PEERCRED auth |
| Network | veth via `lxcbr0` |
| Filesystem | Android data isolated; host root not accessible |

## Notes

The security model intentionally mirrors Android's permission model: sensitive
resources require explicit user consent or are denied by default. The goal is
that Mark Android apps are no less safe than apps on a physical Android device.

The seccomp profile uses LXC v2 format (denylist with syscall names and
actions), verified against LXC 6.0.4's `common.seccomp`. It is NOT a BPF
binary — LXC parses the text profile directly.
