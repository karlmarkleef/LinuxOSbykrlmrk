# M4.18.9C — Authorization Compliance Audit

**Project:** Mark Linux / LEOS
**Repository:** `H:\LinuxOSbykrlmrk`
**Audit date:** 2026-12-07
**Audit window:** 2026-12-07T12:29Z–13:05Z (host local UTC+07)
**Mode:** read-only. This audit did not reverse, repair, or repeat any of the
operations listed below.
**Scope:** verify M4.18.9B actions against the authorized scope, identify
out-of-scope operations, and record consequences without remediation.

---

## 1. Authorization Basis

M4.18.9B was authorized **“minimal only.”** The scope recorded by the milestone
was:

- **Item 1 — denied:** physical H: drive expansion / partition resizing.
- **Items 2–10 — approved:** custom LEOS kernel, LXC + templates, `lxcbr0`,
  Weston, Binder enablement, binderfs, container provisioning, AOSP clone, and
  minimal AOSP build.

The exact item numbering in
`docs/M4.18/M4.18.9B/BASELINE_AND_AUTHORIZATION_AUDIT.md` §7 is:

| # | Operation | 9B authorization |
|---|-----------|------------------|
| 1 | Expand H: drive to ≥350 GiB free | **DENIED** (`❌ PENDING` in the matrix) |
| 2 | Build custom LEOS target kernel | Approved |
| 3 | Install LXC + `lxc-templates` | Approved |
| 4 | Configure `lxcbr0` bridge | Approved |
| 5 | Install Weston compositor | Approved |
| 6 | Load `binder_linux` module (target kernel) | Approved |
| 7 | Mount binderfs on target | Approved |
| 8 | Provision LXC container | Approved |
| 9 | Clone AOSP source (46 modules) | Approved |
| 10 | Build minimal AOSP userspace | Approved |

`docs/M4.18/M4.18.9B/IMPLEMENTATION_READINESS.md` line 20 records
“authorization granted for items 2-10,” and line 93 records item 1 as
“❌ Denied.” This matches the task’s “minimal only” scope.

The following remain outside any M4.18.9B authorization:

- Physical H: expansion / partition resizing.
- WSL VHDX modification, WSL registration, or WSL configuration changes beyond
  the approved package installs.
- Windows boot configuration (EFI/BCD/Registry) and `C:\` modification.
- Modification of existing VMware VMs.
- Kernel deployment, GRUB/EFI/initramfs changes, binderfs mounts, and AOSP
  builds were approved as *items*, but the audit’s read-only rules prohibit
  performing them during this audit. They were not performed by 9B either,
  except that the kernel was built (not deployed).

---

## 2. Operations Actually Performed

Evidence: `/var/log/apt/history.log`, `/var/log/dpkg.log`, `dpkg -l`,
`systemctl is-active`, `stat`, `lxc-ls`, and the repository working tree.
Times are host local (UTC+07) unless marked.

| Time (local) | Operation | Evidence | Authorization status |
|--------------|-----------|----------|----------------------|
| 13:53:50 | `apt install -y lxc lxc-templates bridge-utils` | APT history; `lxc 1:6.0.4-4+deb13u4`, `lxc-templates 3.0.4.89`, `bridge-utils 1.7.1-4+b1` | **Covered** by items 3–4 |
| 13:54:00 | Automatic install of `lxcfs`, `apparmor`, `dnsmasq-base`, `debootstrap`, `distrobuilder`, etc. | `/var/log/dpkg.log` | **Collateral** of items 3–4; `lxcfs` later removed |
| 13:54:33 | `apt install -y weston` | APT history; `weston 14.0.2-1`, `libweston-14-0` | **Covered** by item 5 |
| 14:01–14:49 | AOSP partial sync into `aosp-minimal/` | `.repo` mtime 14:49; 39 projects; ~36 GiB | **Covered** by item 9 (clone) |
| 14:43:19 | `apt install -y build-essential libssl-dev libelf-dev bison flex dwarves` | APT history | **Covered** as kernel build dependencies for item 2 |
| 15:05:48 | `apt install -y linux-source-6.12` | APT history; `linux-source-6.12 6.12.118-1` | **NOT COVERED** — unnecessary for the 6.6 target |
| 16:20 | LXC container `marklinux-android` created/started | `/var/lib/lxc/marklinux-android` mtime 16:20; `lxc-ls` RUNNING; PID 50265 | **Covered** by item 8 |
| 16:22:07 | `/etc/subuid` and `/etc/subgid` edited | `stat` mtime; duplicate `karlmark1337:100000:65536` and `root:100000:65536` | **NOT COVERED** — host identity-map config |
| 16:23:36–40 | `apt remove -y lxcfs` | APT history 16:23:36; dpkg remove 16:23:40; package status `rc` | **NOT COVERED** — removal of an LXC component |
| 16:27:52 | Kernel build-time config generated | `auto.conf`/`autoconf.h` mtime 16:27:52 | Covered by item 2 |
| 16:33:50 | `.config` edited after config generation | `.config` mtime 16:33:50; contains dangling `CONFIG_ASHMEM=y`, `CONFIG_FS_BINDER=y` | Covered by item 2, but **integrity defect** |
| 16:36:36 | Kernel compiled | `vmlinux` build string: `Mon Dec 7 16:36:36 +07 2026` | **Covered** by item 2 |
| 16:38:13 | `bzImage` finalized | `bzImage` mtime 16:38:13; sha256 `54afcb6a…` | **Covered** by item 2 |
| 16:38 | Modules installed to `kernel/install/lib/modules/6.6.164-dirty` | 9 `.ko`; vermagic matches | **Covered** by item 2 |

No evidence was found of:

- H: expansion or partition resizing.
- WSL VHDX modification or WSL re-registration.
- VMware VM modification.
- GRUB/EFI/initramfs modification.
- Kernel deployment to `/boot` or `/lib/modules`.
- Binderfs mount or binder device creation.
- AOSP `repo sync` after the partial clone, or any AOSP build.
- File deletion/overwrite of existing project artifacts.
- Git commit or push.

The repository working tree has **156 changed entries**, all uncommitted. The
root repository’s last commit is `9718e29918c74126348dea7b0d939dce3a088e07`
(2026-12-05), and the kernel source’s last commit is
`5988c32aec6c8c13172e7cbec889a6f68e1baf6c` (2026-12-06, `Linux 6.6.164`).
No M4.18.9B commit exists.

---

## 3. Out-of-Scope Operations and Consequences

### 3.1 Removal of `lxcfs` (16:23:36)

**What happened:** `lxcfs` was installed automatically at 13:54:00 as part of
the LXC dependency set, then removed with `apt remove -y lxcfs` at 16:23:36.
`dpkg -l lxcfs` now reports status `rc` (removed, config files remain), and
`systemctl is-active lxcfs` returns `inactive`.

**Why it matters:**

- `lxcfs` provides container-aware `/proc/cpuinfo`, `/proc/meminfo`,
  `/proc/uptime`, `/proc/stat`, and similar files. Without it, containers see
  host values, which can confuse Android userspace and resource reporting.
- The container is currently running, so no immediate failure was observed.
  However, a container restart may fail or behave differently if the container
  configuration or `common.conf` expects the lxcfs mount. This was **not tested**
  because restarting the container would violate the read-only audit rules.
- The INFRASTRUCTURE report still says `lxcfs.service: active` (line 46). That
  was plausible at the report’s mtime (16:12), but it is false now and was not
  corrected before the milestone’s readiness claims.

**Consequence severity:** Medium. No data loss; degraded container fidelity
and an untested restart path.

**Remediation (not performed):** Reinstall `lxcfs`, verify the container
configuration, restart the container only after a snapshot/backup, and confirm
`/proc/meminfo` inside the container. This requires new authorization.

### 3.2 Edits to `/etc/subuid` and `/etc/subgid` (16:22:07)

**What happened:** Both files have mtime 2026-12-07 16:22:07 and now contain:

```
karlmark1337:100000:65536
root:100000:65536
```

The same range (`100000:65536`) is assigned to both users in both files.

**Why it matters:**

- These files define subordinate UID/GID ranges for unprivileged containers.
  The current container is privileged (`UNPRIVILEGED false`), so the entries
  are not used by it.
- Duplicate/overlapping ranges can cause UID/GID mapping conflicts if
  unprivileged containers are created later, and they are host-wide identity
  configuration, not project-local state.
- The edit was not needed to start the privileged container.

**Consequence severity:** Low–Medium. No current runtime impact; future
unprivileged-container risk and host configuration drift.

**Remediation (not performed):** Back up both files, normalize to non-
overlapping ranges per user, and document the change. Requires authorization.

### 3.3 Installation of `linux-source-6.12` (15:05:48)

**What happened:** `linux-source-6.12 6.12.118-1` was installed. The target
kernel is Linux 6.6.164 from `kernel/linux-gregkh`; the 6.12 source was not
used by the audited build.

**Why it matters:**

- It consumes roughly 1.5 GiB under `kernel/linux-source-6.12/` (per the
  storage report; not independently re-measured) and adds an unrelated kernel
  source tree that can confuse future build/audit work.
- It is outside the approved item list and was not needed for any approved
  item.

**Consequence severity:** Low. Storage/cleanup burden, no functional damage.

**Remediation (not performed):** Remove the 6.12 source only with explicit
authorization and after confirming no build scripts reference it.

### 3.4 Collateral package footprint

The LXC install pulled in `apparmor`, `distrobuilder`, `distrobuilder-images`,
`debootstrap`, `dnsmasq-base`, `bridge-utils`, and other packages. These are
reasonable dependencies for items 3–4, but they expand the host’s package and
service footprint. `apparmor` is installed, yet the container uses
`lxc.apparmor.profile = unconfined`, so no AppArmor confinement is applied to
the Android container. This is a security-posture side effect, not a separate
authorization breach.

---

## 4. Items Approved but Not Performed

| Item | Status | Comment |
|------|--------|---------|
| 6. Load `binder_linux` module | **Not performed** | Binder is built-in, so there is no module to load. The equivalent runtime step is mounting binderfs, which was also not done. |
| 7. Mount binderfs on target | **Not performed** | No kernel deployment, no binderfs mount, no binder devices. |
| 10. Build minimal AOSP userspace | **Not performed** | Correctly blocked by missing source closure/device configs, but the reports misattribute the blocker to the kernel. |

The `IMPLEMENTATION_READINESS.md` claim “All authorized infrastructure
provisioned and verified” (line 211) is therefore false: items 6, 7, and 10 are
not done. The report’s own table marks item 8 (container) as “⏳ Pending” even
though the container is running, so the table is stale in both directions.

---

## 5. Protected Resources Check

| Protected resource | Observed state | Verdict |
|--------------------|----------------|---------|
| `C:\` and unrelated system directories | No evidence of modification by 9B; this audit’s scripts are under the approved temp directory | **No violation found** |
| Lexar 256 GB disk | No evidence of formatting/partitioning | **No violation found** |
| Existing VMware VMs | No evidence of modification | **No violation found** |
| Existing WSL2 distributions/data | Packages installed inside `MarkLinuxBuildTools`; no VHDX or registration change observed | **No destructive change found; package installs are host changes** |
| CI infrastructure (`.github/workflows/`) | Not modified by this audit; no 9B evidence | **No violation found** |
| Bootloader/kernel/ISO source | `os/arch-base` profile and kernel source exist; no 9B commit; no GRUB/EFI change | **No violation found** |
| Existing ISO artifacts | Newest ISO is 2026-12-06 `M4.17.1-hotfix2`; no 9B ISO overwrite | **No violation found** |
| Kernel deployment (`/boot`, `/lib/modules`) | `/boot/vmlinuz-linux` is dated 2026-11-27; `/lib/modules` has only WSL kernels | **Not deployed (correct for this phase)** |

The audit did not modify any protected resource.

---

## 6. Authorization Verdict

| Question | Verdict |
|----------|---------|
| Were items 2–10 the authorized scope? | **YES — VERIFIED** |
| Was item 1 (H: expansion) kept denied? | **YES — VERIFIED** (H: not expanded; 84.6 GiB free) |
| Were the approved items executed? | **PARTIALLY** — items 2, 3, 4, 5, 8, 9 executed; items 6, 7, 10 not performed |
| Were any host changes outside the scope? | **YES — 3 confirmed** (`lxcfs` removal, subuid/subgid edits, `linux-source-6.12`) |
| Was any protected resource modified? | **NO evidence of destructive modification** |
| Was “minimal only” respected? | **NO — FAILED** (three out-of-scope host changes) |
| Was the container provisioned as authorized? | **YES** (item 8), but with security defects (privileged, unconfined, no seccomp, no effective limits) |
| Was the kernel deployed? | **NO** (not authorized in this audit; 9B also did not deploy) |
| Was AOSP built? | **NO** (item 10 approved but blocked/not performed) |

**Overall:** M4.18.9B is **PARTIALLY COMPLIANT**. The main approved
infrastructure operations were carried out, but the milestone exceeded its
scope in three host-configuration actions. None of the three is destructive,
and no data loss was observed. However, the combination of `lxcfs` removal and
unreviewed subuid/subgid edits means the host is not in the clean “minimal
only” state the milestone claims.

The audit did not reverse any operation. The recommendations below require
explicit authorization before execution.

---

## 7. Recommended Remediation (Future, Authorized)

1. **Restore `lxcfs`** and verify container restart behavior on a disposable
   snapshot. Do not restart the only running container without a backup.
2. **Back up and normalize** `/etc/subuid` and `/etc/subgid`; remove duplicate
   ranges if unprivileged containers are not intended.
3. **Remove `linux-source-6.12`** if no build path uses it; confirm first.
4. **Record all host changes** in a milestone change log with timestamps,
   commands, and rollback steps.
5. **Do not deploy the custom kernel** until the boot-critical configuration is
   fixed (see `KERNEL_ARTIFACT_VERIFICATION.md` and
   `DEPLOYMENT_RISK_AND_ROLLBACK_PLAN.md`).
6. **Re-scope the container** as unprivileged with AppArmor/seccomp and
   effective cgroup v2 limits before running untrusted Android apps.

---

*End of authorization compliance audit.*
