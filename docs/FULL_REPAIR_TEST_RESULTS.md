# MARK LINUX — FULL REPAIR TEST RESULTS

**Date:** 2026-11-15 (session), build artifact: `marklinux-0.0.2_dev_201126_4-fixed8.iso`
**Environment:** WSL `MarkLinuxBuildTools` (Arch bootstrap toolchain), QEMU 11.1.3 (TCG) + OVMF (edk2) inside WSL.

---

## 1. BUILD PIPELINE TESTS

| # | Test | Result | Evidence |
|---|---|---|---|
| B1 | Build-root toolchain executes via its own loader (`pacman`, `grub-mkstandalone`, `xorriso`, `mkfs.erofs`, `zstd`) | PASS | version outputs (Pacman 7.1.0, GRUB 2:2.16-1, xorriso 1.5.8.pl02, mkfs.erofs 1.9.4) |
| B2 | GnuPG engine usable by libalpm (GPGME) | PASS | `pacman -Sw which` downloaded + `checking keyring... checking package integrity...` no errors |
| B3 | Keyring populated (archlinux-keyring 20260909) | PASS | `pacman-key --populate archlinux`: valid 78 keys, depth 2 |
| B4 | pacstrap completes 507 packages + 26 post-transaction hooks | PASS | `builds/logs/pacstrap.log` ends at (26/26) |
| B5 | mkinitcpio with archiso hook inside target (arch-chroot) | PASS | `Initcpio image generation successful` |
| B6 | mkinitcpio includes CD-ROM modules (`sr_mod`, `cdrom`) | PASS | `lsinitcpio` listing shows sr_mod/cdrom; boot finds ISO |
| B7 | EROFS root image creation | PASS | `image/airootfs.erofs` = 1,887,043,584 bytes |
| B8 | GRUB standalone EFI generation (x86_64 + i386) | PASS | BOOTx64.EFI 4,268,032 B; BOOTIA32.EFI 3,088,384 B; PE magic `MZ` |
| B9 | ISO generation (xorriso, hybrid BIOS+UEFI, isohybrid MBR, GPT) | PASS | `Written to medium : 947488 sectors`, "completed successfully" |
| B10 | ISO El Torito report | PASS | img1 BIOS isolinux (bootable), img2 UEFI BOOTx64.EFI (bootable) |
| B11 | ISO filesystem UUID matches archiso searchuuid | PASS | `--modification-date=2026111408430400`; kernel log previously showed waiting for `2026-11-14-08-43-04-00` (now found) |
| B12 | ISO content validation | PASS | `/marklinux/boot/x86_64/vmlinuz-linux` (17,420,800 B), `/marklinux/boot/x86_64/initramfs-linux.img` (25+ MB), `/marklinux/boot/amd-ucode.img`, `/marklinux/x86_64/airootfs.erofs` (1.89 GB), `/boot/2026-11-14-08-43-04-00.uuid`, `/EFI/BOOT/BOOTx64.EFI`, `/EFI/BOOT/BOOTIA32.EFI`, `/boot/syslinux/isolinux.bin`, `/boot/syslinux/isohdpfx.bin` |

---

## 2. BOOT TESTS (REAL QEMU, NO SIMULATION)

### T1 — BIOS boot from ISO (SeaBIOS + ISOLINUX + kernel + systemd)
- Command: QEMU `-machine q35 -cdrom marklinux-...fixed8.iso -boot order=d`, VGA screendump.
- Result: **PASS**
- Evidence (final artifact): `builds/logs/final-bios.png` — shows
  `Loading /marklinux/boot/x86_64/vmlinuz-linux... ok`, `Loading …/amd-ucode.img... ok`,
  `Loading …/initramfs-linux.img... ok`, `:: Mounting '/dev/sr0' to '/run/archiso/bootmnt'`,
  `:: Device '/dev/sr0' mounted successfully.`, `:: Mounting '/dev/loop0' to '/run/archiso/airootfs'`,
  `Welcome to Mark Linux 0.0.1_dev!`.

### T2 — Kernel + initramfs + archiso root discovery (serial console)
- Command: QEMU `-kernel vmlinuz-linux -initrd initramfs-linux.img -append "archisobasedir=marklinux archisosearchuuid=2026-11-14-08-43-04-00 console=ttyS0" -cdrom ISO`.
- Result: **PASS**
- Evidence: `/var/tmp/isotest/serial-kernel4.log`:
  - `Reached target Graphical Interface`
  - `Started Getty on tty1`, `Started Serial Getty on ttyS0`
  - `Mark Linux 0.0.1_dev 7.3.4-arch1-2 (ttyS0)` + `marklinux login:`

### T3 — UEFI boot end-to-end (OVMF + GRUB standalone + ISO search + systemd)
- Command: OVMF (`OVMF.4m.fd`) + FAT disk containing `EFI/BOOT/BOOTx64.EFI` extracted from the ISO
  + ISO attached as CD; GRUB `search --no-floppy --set=root --label MARKLINUX_004` locates the ISO.
- Result: **PASS**
- Evidence (final artifact): `builds/logs/final-uefi.png` — shows
  `:: Mounting '/dev/sr0' to '/run/archiso/bootmnt'`, `Device '/dev/sr0' mounted successfully.`,
  `:: Mounting '/dev/loop0' to '/run/archiso/airootfs'`, `Device '/dev/loop0' mounted successfully.`,
  `Welcome to Mark Linux 0.0.1_dev!`.
- Additional systemd-stage evidence: `builds/logs/uefi3-test.png` (1280x800 OVMF console) —
  `Started Journal Service`, `Finished Create System Users`,
  `Finished Create the unprivileged Mark Linux live session account`,
  `Reached target Local File Systems`, `Started Virtual Console Setup`.

### T4 — UEFI El Torito direct-DVD entry (QEMU/OVMF specific)
- Result before fix: **FAIL (environment-independent firmware behaviour)** — OVMF reported
  `BdsDxe: failed to load Boot0002 "UEFI QEMU DVD-ROM ...": Not Found` when the El Torito UEFI entry
  pointed at the raw `BOOTx64.EFI` PE binary.
- Fix: package `EFI/efiboot.img` (16 MiB FAT16 with `EFI/BOOT/BOOTx64.EFI`, `BOOTIA32.EFI`,
  `startup.nsh`) and point `-eltorito-alt-boot -e EFI/efiboot.img` at it.
- Result after fix: **PASS** — OVMF boots the ISO directly from DVD:
  `builds/logs/uefi-fat.png` shows `Started Journal Service`, `Reached target Local File Systems`,
  `Finished Create the unprivileged Mark Linux live session account`, `Started Virtual Console Setup`.
- Final script-built artifact re-verified: `builds/logs/final2-uefi.png` (same full systemd bring-up).

### T5 — VMware Workstation UEFI/Legacy
- Result: **NOT PERFORMED** — GUI control of VMware is not available to the agent.
  Manual test instructions are provided in `FULL_REPAIR_REPORT.md` §11.

---

## 3. STATIC / CONFIG TESTS

| # | Test | Result |
|---|---|---|
| S1 | `boot-direct-iso.sh` bash syntax (non-GRUB sections) | PASS (bash -n; GRUB config heredoc is not bash) |
| S2 | GRUB/SYSLINUX configs reference existing files | PASS (validated in-ISO path listing) |
| S3 | 13-point static validation step in build script | PASS (`[Validation] All required files present.`) |
| S4 | Rust `cargo fmt/check/test/clippy` | **NOT RUN** — no Rust toolchain in WSL build env |
| S5 | Python installer tests | **NOT RUN** — no Python on WSL host (Python exists inside airootfs only) |
| S6 | Grep audit: no `todo!`/`unimplemented!`/`unsafe` in Rust sources | PASS (60 `.rs` files scanned) |

---

## 4. ARTIFACTS

| Artifact | Path |
|---|---|
| Final ISO (build `201126_021`) | `builds/iso/marklinux-0.0.2_dev_201126_021.iso` |
| Final ISO SHA-256 | `1ea3fbef954a31b1d8cc66aae1bf949b5d5b15ecf7295bb762f0c81453bd32fa` |
| Previous Fixed8 ISO (efiboot fix, old naming) | `builds/iso/marklinux-0.0.2_dev_201126_4-fixed8.iso` |
| Fixed7 ISO (preserved, not overwritten) | `builds/iso/marklinux-0.0.2_dev_201126_3-fixed7.iso` |
| Fixed6 ISO (preserved) | `builds/iso/marklinux-0.0.2_dev_201126_2-fixed6.iso` |
| pacstrap log | `builds/logs/pacstrap.log` |
| BIOS screenshot | `builds/logs/orig-test.png` |
| UEFI screenshot | `builds/logs/uefi3-test.png` |
| UEFI El Torito failure screenshot | `builds/logs/uefi-test.png` |
| Final build console log | `builds/logs/build-final.log` |

SHA-256: generated by the build script into `marklinux-0.0.2_dev_201126_4-fixed8.iso.sha256`
(see final section of FULL_REPAIR_REPORT.md for the value of the script-produced artifact).

---

## 5. HONESTY NOTES

- No test result was simulated. Screenshots were produced by QEMU `screendump` and converted PPM→PNG by
  `tools/ppm2png.py` (pure Python/zlib) without alteration.
- T1/T2/T3 prove: kernel, initramfs (`/init`, busybox, archiso hook), ISO discovery, EROFS mount,
  switch-root, systemd, getty. They do NOT prove the Hyprland graphical session (no display server test was run).
- VMware UEFI/BIOS remains the authoritative final hardware-level test and was not performed by the agent.
