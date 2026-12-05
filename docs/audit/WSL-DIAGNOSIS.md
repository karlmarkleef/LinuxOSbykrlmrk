# WSL Build Environment Diagnosis — Mark Linux

Date: 2026-11-14
Project root: `H:\LinuxOSbykrlmrk`

---

## Phase 1 — Read-Only Diagnosis

No changes were made to the WSL distro, filesystem, or project source during this phase.

### 1. WSL Distro Inventory

```
wsl.exe --list --verbose
```

| Name | State | Version |
|------|-------|---------|
| Debian-Recovered | Stopped | 2 |
| MarkLinuxBuildTools | Stopped | 2 |

### 2. `MarkLinuxBuildTools` Distro Identity

**VERIFIED:** The WSL distro named `MarkLinuxBuildTools` is **Debian GNU/Linux 13 (trixie)**, NOT Arch Linux.

```
PRETTY_NAME="Debian GNU/Linux 13 (trixie)"
NAME="Debian GNU/Linux"
VERSION_ID="13"
VERSION_CODENAME=trixie
ID=debian
```

Kernel:
```
Linux DESKTOP-VK88JP7 6.18.54.1-microsoft-standard-WSL2 #1 SMP PREEMPT_DYNAMIC Tue Oct  6 19:13:07 UTC 2026 x86_64 GNU/Linux
```

### 3. glibc Version (Debian Host)

```
ldd (Debian GLIBC 2.41-12) 2.41
```

The host WSL distro (Debian) ships **glibc 2.41-12**.

### 4. `pacman` Availability

**VERIFIED:** `pacman` is NOT installed in the Debian WSL environment.

```
which pacman  → not found
pacman --version → command not found
pacman -Q glibc → command not found
```

`pacman` is an Arch Linux package manager and is not available on Debian.

### 5. Arch Linux Bootstrap Root

An Arch Linux bootstrap root exists at:
`/var/tmp/marklinux-bootstrap/root.x86_64/` (inside the WSL distro)

- Bootstrap version: `2026.11.01` (from `version` file)
- Package list includes `pacman 7.1.0.r9.g54d9411-3`, `glibc 2.44+r50+g1848099f063e-1`, `arch-install-scripts 32-1`, etc.
- Top-level directory structure looks like a proper Linux root (`bin → usr/bin`, `usr/`, `etc/`, `var/`, etc.)

### 6. Arch `pacman` Binary — Direct Execution

**VERIFIED:** Running the Arch `pacman` binary directly from the bootstrap root fails.

```
/var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/pacman --version
→ error while loading shared libraries: libalpm.so.16: cannot open shared object file: No such file or directory
```

`libalpm.so.16` exists only inside nested `erofs_extracted/` and `erofs6/` subdirectories under the Arch root (likely leftover from an ISO build extraction), not at the expected `/usr/lib/` path.

### 7. Arch `arch-chroot` — Previous Failure

The previously reported error:
```
undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE
```

This is a **glibc version mismatch**:
- **Debian host glibc:** 2.41-12
- **Arch bootstrap glibc:** 2.44+r50+g1848099f063e-1

Arch binaries compiled against glibc 2.44 reference symbols (like `__pointer_chk_guard`) that may not resolve correctly when the Arch root is chrooted from a Debian host with glibc 2.41.

### 8. H: Drive Mount Status in WSL

**VERIFIED:** The H: drive is NOT mounted inside the `MarkLinuxBuildTools` WSL distro. The `mount` output shows no `/mnt/h` or `/h` entry. Project source at `H:\LinuxOSbykrlmrk` is not accessible from within this WSL distro without additional mount configuration.

### 9. `mkarchiso` Availability

**VERIFIED:** `mkarchiso` is not available. `arch-install-scripts` (which provides `mkarchiso`) is listed in the Arch bootstrap pkglist but is not installed/usable from the Debian WSL environment.

---

## Root Cause

The `MarkLinuxBuildTools` WSL distro is **Debian GNU/Linux 13 (trixie)**, not Arch Linux. An Arch Linux bootstrap root was extracted into this Debian environment, but:

1. Arch Linux binaries (pacman, mkarchiso, etc.) are compiled against Arch's glibc 2.44 and cannot run correctly on a Debian host with glibc 2.41.
2. The Arch bootstrap root appears to be an incomplete erofs extraction (libalpm.so.16 found only in nested `erofs*` directories, not at `/usr/lib/`).
3. `pacman` and `mkarchiso` are Arch-specific tools and are not packaged for Debian.

**Fundamental incompatibility:** You cannot run Arch Linux's package manager (`pacman`) or build tools (`mkarchiso`) on a Debian userspace. The WSL distro itself is the wrong distribution for the task.

---

## Diagnosis Summary

| Check | Result |
|-------|--------|
| WSL distro `MarkLinuxBuildTools` exists | VERIFIED |
| Distro is Arch Linux | **NO — Debian GNU/Linux 13 (trixie)** |
| `pacman` installed | **NO** |
| `mkarchiso` installed | **NO** |
| Arch bootstrap root present | VERIFIED (at `/var/tmp/marklinux-bootstrap/root.x86_64/`) |
| Arch `pacman` runs directly | **NO** (missing `libalpm.so.16`) |
| Arch `arch-chroot` works | **NO** (glibc symbol error) |
| H: drive mounted in WSL | **NO** |
| `__pointer_chk_guard` error confirmed | VERIFIED |

### Classification: BLOCKED

The WSL build environment cannot be repaired to build Arch Linux ISOs because the WSL distro is Debian, not Arch Linux. No amount of package restoration, glibc fixing, or library copying within the constraints (no distro reinstall, no glibc replacement, no VMware migration) can make Arch's `pacman` and `mkarchiso` run reliably on Debian.

---

## Recommended Paths Forward (require user decision)

**Option A: Install Arch Linux as a separate WSL distro** (alongside existing Debian)
- Does not violate "do not delete/reinstall existing WSL distro"
- Would provide a proper Arch userspace with `pacman` and `mkarchiso`
- Requires downloading Arch WSL rootfs and importing via `wsl --import`

**Option B: Use the VMware Arch Build VM** (already created)
- VMX and VMDK exist at `H:\LinuxOSbykrlmrk\tools\arch-builder\vm/`
- Arch ISO downloaded at `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso`
- Requires user to power on VM through VMware GUI (headless start blocked by modal dialog)
- But user previously said "Do NOT migrate the build environment to VMware"

**Option C: Abandon WSL-based ISO building**
- Use VMware VM for ISO building instead
- Contradicts user's stated preference to continue using WSL

Please select an option or provide alternative direction.
