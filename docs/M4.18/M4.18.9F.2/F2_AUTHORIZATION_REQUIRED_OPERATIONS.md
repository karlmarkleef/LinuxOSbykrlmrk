# M4.18.9F.2 — Operations Requiring Authorization

None of the operations below were performed. F.2 stayed within the read-only
+ project-source boundary. Each item lists what is needed, why, and its risk.

## A. Binder runtime verification (highest priority for closing F.2)

| Op | Action | Why needed | Risk |
|----|--------|-----------|------|
| A1 | Decide the runtime kernel for the container (run `marklinux-android` under LEOS `6.6.164-leos-m4.18.9e`, not the WSL distro kernel) | The WSL kernel has `# CONFIG_ANDROID_BINDER_IPC is not set`; Binder is impossible there | Architecture decision; may require running the container inside a LEOS VM rather than WSL |
| A2 | `lxc-start -n marklinux-android` | Container is STOPPED | Low (it was running during 9C) |
| A3 | Mount binderfs inside the container (`mount -t binder binder /dev/binderfs`) | Needed to create Binder devices for the container | Low on a Binder-capable kernel; confined to container IPC ns |
| A4 | Run `tools/leos-binder-smoke` inside the container | The only way to claim IPC verified | None beyond A3 |

## B. From F.1 (still outstanding, unchanged)

| Op | Action |
|----|--------|
| B1 | Install `libseccomp-dev` in `MarkLinuxBuildTools` so `mai-security-manager` tests link |
| B2 | Normalize `/etc/subuid` / `/etc/subgid` (remove duplicate `100000:65536` for both users) per `UID_GID_MAPPING_PROPOSAL.md` |
| B3 | Apply the least-privilege LXC template (`marklinux-android-lxc-config.template`) — converts to unprivileged, adds `lxc.idmap`, seccomp, cgroup2 |
| B4 | Create/attach AppArmor profile allowing binder mounts for the container |

## C. Follow-up source work (no host privilege, but out of F.2 scope)

| Op | Action |
|----|--------|
| C1 | Wire `BinderPreflight` into `mai-android-runtime` startup as a gate |
| C2 | Add a `cargo` example or small bin exposing `BinderPreflight` for ops use |
| C3 | Rebuild `leos-binder-smoke` for the container rootfs arch |

## Recommended order

1. A1 (kernel/runtime decision) — blocks everything else.
2. B1 (unblocks security-manager tests).
3. A2–A4 (Binder IPC verification) once A1 is settled.
4. B2/B3/B4 (container hardening) — can proceed in parallel with A once
   authorized; B3 depends on B2.