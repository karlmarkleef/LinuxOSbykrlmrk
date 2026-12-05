# Mark Linux Initial Audit — 2026-11-14

**Project:** Mark Linux 0.0.1_dev, build `1101126_1`  
**Root:** `H:\LinuxOSbykrlmrk`  
**Audit mode:** Read-only source, configuration, artifact, test, storage, and VMware inspection. This report was written before any production-code/configuration repair. No VM was started and no virtual disk was opened or changed.

## Executive summary

This is an existing, early-stage ArchISO distribution with a Hyprland desktop, a real privileged installer backend, hardware inventory, and several Rust management tools. It is not a completed desktop OS. The latest ISO exists, but the test evidence does not establish that this particular image boots or installs successfully: the most recent captured QEMU boot predates the Nov. 12 image, and no VMware installer run was performed in this audit.

The worktree was already substantially dirty before this audit. It contains user/local modifications to VMware virtual disks/configuration, ISO media, logs, NVRAM, and scoreboards, plus untracked desktop-overlay executables and a VMware clone. Those files are being preserved. The designated VMware test VM has no snapshot, has multiple CD/DVD references, and its clone/backing relationship is not yet verified; destructive testing is therefore not safe yet.

The current source validator fails because five desktop overlay executables have no executable-mode entries. Installer unit tests and the two other Python suites run here passed. More importantly, static review found installer authorization and target-identification risks that should be repaired and regression-tested before any install test.

## 1. Original project condition and source layout

- The Git checkout is on `main`, **2 commits ahead and 1 behind** `origin/main`.
- At audit start the worktree already contained tracked edits/deletions to VMware `.vmdk`, `.vmx`, `.nvram`, `.iso`, `.log`, scoreboard and lock files. It also contained untracked installer-app executables, a systemd wants directory, a `tools/Clone` VM, and VM lock directories. No Git cleanup, reset, checkout, or synchronization was attempted.
- The repository has 552 directories and 2,842 files including `.git`, build outputs, ISOs, WSL and VMware data. Allocated usage reported by `du`: **69,677,773,824 bytes (~64.9 GiB)**.
- Main areas are `os/arch-base`, `os/packages`, `scripts/build`, `installer`, `core`, `desktop`, `windows`, `android`, `tests`, `tools`, and `builds`.
- The OS uses upstream Arch Linux packages and ArchISO profiles. No separate custom kernel `.config` or patched kernel source was found in the project layout; kernel configuration is represented through upstream package/profile and initramfs/boot configuration.

### Storage and environment at audit time

| Item | Observed value |
|---|---:|
| C: free space | 27 GiB (unchanged before/after this audit) |
| H: free space | 233 GiB |
| `builds/` allocated | 14,993,374,208 bytes (~14.0 GiB) |
| `builds/artifacts/` | 94,275,584 bytes (~90 MiB) |
| `builds/cache/` | 707,877,888 bytes (~675 MiB) |
| `builds/tmp/` | 62,464 bytes (~61 KiB) |
| `tools/` allocated | 47,735,915,520 bytes (~44.5 GiB) |
| `tools/wsl-build/ext4.vhdx` | 28,140,752,896 bytes (~26.2 GiB) |
| All project `.vmdk` files, logical sum | 17,690,135,530 bytes (~16.5 GiB) |
| Designated VM disk, logical size | 6,713,507,840 bytes (~6.25 GiB) |
| Existing clone disk, logical size | 6,688,669,696 bytes (~6.23 GiB) |
| C: project-operation usage during this audit | No measurable change; test temp paths were set to H: |

`CARGO_HOME` and `CARGO_TARGET_DIR` are unset. `TMP`, `TEMP`, and `TMPDIR` resolve to `/tmp`; the Python checks were run with temporary paths overridden to `H:/LinuxOSbykrlmrk/builds/tmp`. Cargo/Rust binaries are installed under the Windows user profile on C:, so the host toolchain itself remains unavoidable C: usage. No permanent environment variables were changed.

## 2. Build and image audit

- Current ISO: `builds/iso/marklinux-0.0.1_dev_1101126_1-x86_64.iso`, **1,910,718,464 bytes**.
- SHA-256 was computed for both the current build output and `tools/marklinux-new.iso`: `29017c0d2b978433d3c60cee0e56e2743ec7d1d4165e97cc2644dd7dc4901558`. The two files match byte-for-byte by hash; the designated VM points at `tools/marklinux-new.iso`.
- The Nov. 12 build log reports successful ArchISO image generation. Its earlier build and some older checksum/document entries refer to different ISO hashes. `docs/DEVELOPMENT_STATUS.md`, `CHANGELOG.md`, and other documentation have not caught up to this current image.
- Existing verification evidence covers older BIOS/direct-kernel QEMU boots from Nov. 9–10. There is no verified boot/install result for the Nov. 12 ISO in this audit. Actual UEFI firmware boot, current-image VMware boot, full installation, and installed-OS first boot remain unverified.
- `build-base-iso.sh` refuses to overwrite an existing ISO and checksum, which is protective, but has no explicit alternate output-path option. Its free-space preflight measures the isolated Linux build root, not available space on H: where the ISO/log are written.
- The ordinary desktop build stages the hardware scanner and installer sources. The separate MCP build handles runtime/PE/APK tools. Several current overlay binaries are untracked and are not reproducibly generated by the ordinary desktop build; the ISO log also warns that MCP helper binaries are missing from the normal overlay.

### Verified source-validator failure

`py -3.11 -B tests/validate_source.py` exited **1**. All checks except executable-mode coverage passed. The failed check names:

- `/usr/local/bin/mark-control-center`
- `/usr/local/bin/mark-mouse`
- `/usr/local/bin/mark-power`
- `/usr/local/bin/mark-settings`
- `/usr/local/bin/mark-store`

Those files exist as untracked ELF binaries in the desktop overlay. `profiledef.sh` explicitly notes that mkarchiso does not preserve overlay modes, but its `file_permissions` table omits these names. The validator correctly detects the gap. Their proper reproducible build/staging path is also missing.

### Live session/service risk

The desktop profile includes `marklinux-live-user.service` and tty1 autologin expects user `mark`. However, the checked-in `multi-user.target.wants` directory contains only `mark-vmtoolsd.service` and `vmtoolsd.service`; there is no `marklinux-live-user.service` enablement entry. The only inspected profile script that creates the live account is `marklinux-live-user`. This is a high-risk static finding for live-session startup, not a verified current-ISO boot failure.

## 3. Installer audit and safety status

The current source contains a real full-disk installer; it is not just the old plan-only GUI described in several documents. It gathers settings, shows the target, asks the GUI user to type `ERASE`, invokes the privileged backend, partitions/formats the selected disk, copies the live root/boot files, installs GRUB, and verifies the result.

The installer has unit coverage for helper/layout/planner functions, but no end-to-end test of the destructive `Installer.run()` path, failure rollback, polkit authorization, or GUI cancellation. The backend is **not approved for destructive VMware testing yet** because static review found:

1. The GUI's typed confirmation is bypassable: the GUI invokes `pkexec ... mark-install --yes`, and the live polkit rule authorizes the exact backend with `YES`. A same-user process can invoke the privileged backend without passing through the GUI confirmation.
2. Live-media protection compares target path to source path in the wrong direction for a common `/dev/sda1` source versus `/dev/sda` target. Mount checks are textual and can miss aliases; mount-table read errors are swallowed.
3. Target identity is not bound to the selected disk's stable identity (model/serial/path); a larger disk at the same device path is accepted.
4. The root logger appends to predictable `/tmp/marklinux-install.log` without safe exclusive/no-follow creation, creating a privileged symlink risk.
5. GUI process-start/error/cancel handling can leave the destructive backend running after the progress dialog fails or is closed.
6. The installation is non-transactional after the first wipe; later errors do not restore the disk.
7. The backend's `--dry-run` is not a real plan/validation pass, and a few GUI defaults differ from documented RAM-adaptive filesystem/swap choices.

These are static code findings; no installer or destructive command was run.

## 4. Desktop and platform functionality audit

The requested product components are only partially present:

| Requested area | Current audited state |
|---|---|
| Mark Settings | GTK app exists; System page shows live hardware/power data. Other categories are static placeholder text; settings are not saved. |
| Control Center | GTK UI exists with limited quick actions. Backend has broader Wi-Fi/Bluetooth/audio/brightness/battery routines, but the UI does not expose all of them; errors are suppressed in some controls. The active `Super+G` path is a separate Zenity menu. |
| Launcher | Uses upstream Fuzzel and nwg-dock. No Mark-specific launcher implementation/app menu was found. |
| Store | Pacman backend supports command execution for search/query/install/remove, but frontend displays only an installed-package count; no real search/install/update/remove UI. |
| Mouse/context menu | `mark-mouse` is a scaffold message; no Mark mouse-management or context-menu behavior. |
| Power | Rust backend has real logind/Hyprland actions, but Settings integration and persistent preference controls are incomplete. Capability parsing has correctness risks. |
| Wallpaper | Hyprpaper config sets a fixed wallpaper; there is no picker/persistence UI. |
| Windows/Android | Runtime/PE/APK inspection and wrappers exist, but Android install can fail open on inspection errors; prefix manager manifest lacks its declared Rust entry point and path handling needs hardening. |

Additional static risks: power capability parsing treats `/sys/power/state` as a single exact value; a lid-action round trip can change `power-off` to `Sleep`; `windows/prefix-manager` has no declared `src/main.rs` or `src/lib.rs`, and recursive prefix deletion accepts unchecked paths; APK central-directory parsing mishandles non-empty extra/comment fields and malformed entries can still be marked valid; the APK wrapper does not check `valid_apk` before installing; Windows launcher code embeds JSON into Python source unsafely. These require regression tests and verification before being considered repaired.

## 5. Baseline tests run during audit

All Python test commands used Python 3.11 with `-B` and H:-hosted temp settings. Rust checks used the installed Rust 1.99.1 Windows MSVC toolchain with `CARGO_TARGET_DIR` on H:.

| Check | Result |
|---|---:|
| `tests/validate_source.py` | **Failed**: 5 missing executable-mode declarations (above) |
| `installer/tests` | **22 passed** |
| `tools/benchmark/tests` | **6 passed** |
| `windows/dependency-manager/tests` | **6 passed** |
| `cargo check --locked --offline --all-targets` for hardware detector, runtime manager, PE inspector, and APK inspector | **4/4 succeeded**; warnings include one dead-code function and an unused import |
| `cargo test --locked --offline --all-targets` on the Windows MSVC host for those four Rust crates | **Blocked before tests**: the resolved `link.exe` is the bundled Git/MSYS utility, not an MSVC linker; execution failed (`Access is denied`, OS error 5) |
| The same four Rust crates tested inside the existing Arch build root in WSL | **30 passed** (8 hardware detector, 7 runtime manager, 10 PE inspector, 5 APK inspector); all four crate commands exited 0. The mount cleanup reported `target is busy`, but a follow-up confirmed the project mount is no longer active. |
| `cargo fmt --check` across 10 Rust manifests | **Failed** for power-manager, Control Center, Settings, Store (formatting diffs); also fails for prefix-manager because declared `src/main.rs` is absent. The other five checked manifests passed. |

No ISO build, installer run, guest boot, or VM disk operation was performed in the audit. Existing claims of Rust/ISO results in docs/logs were not treated as proof of the current worktree/image. Rust outputs were directed to `builds/artifacts/windows-rust-baseline` and `builds/artifacts/arch-rust-baseline` on H:, with the successful Arch test log at `builds/logs/baseline-rust-arch-20261114b.log`. H: free space was 233 GiB before Rust checks and 232 GiB afterward; C: remained at 27 GiB free.

## 6. VMware preflight and protection boundary

- VMware Workstation 26.0.1 is installed at `C:\Program Files\VMware\VMware Workstation`. The VMware GUI/services were running, but `vmrun -T ws list` returned **0 running VMs**.
- `vmrun -T ws listSnapshots` for the requested VM returned **0 snapshots**.
- `tools/marklinux-install-test.vmx` has the requested display name and points to `tools/marklinux-install-test.vmdk` plus `tools/marklinux-new.iso`. The config assigns **8 vCPU / 16 GiB RAM**, uses EFI and NAT, and has multiple CD/DVD entries including `I:\linux.iso`; VNC is enabled on port 5901. No physical-disk passthrough is visible in the VMX text, but the VMDK descriptor/backing chain has not yet been verified.
- A separate `tools/Clone` VM and disk exist, but the clone's independent/full-copy status has not been established. Lock directories/files are present and were not deleted.

**Safety decision:** no VM was started and no installer test was attempted. Before destructive testing, resolve CD sources, verify the target VMDK type/backing chain, use a confirmed disposable disk or a VMware snapshot/verified full clone, and keep CPU/RAM allocation reasonable. The present configuration alone is not proof that installation can only affect an isolated disk.

## 7. Audit conclusion and next work

The current project is an early, real Arch-based OS with working build history and meaningful components, but the source and docs disagree about installer maturity, the current tree fails a source integrity check, key live-session/startup and application packaging are incomplete, and several installer/platform paths have security/correctness risks. No production source/configuration was modified before this audit report.

Next steps are to repair high-confidence packaging and startup blockers, add failing regression tests before safety/code fixes, run Rust builds/tests with outputs and caches directed to H:, and update the documentation to match verified source behavior. The full original task's feature names are present, but detailed UI/behavior acceptance criteria are not supplied; implementation must be incremental and based on existing architecture. VMware install validation remains gated on proving disk isolation and protecting the existing test disk.
