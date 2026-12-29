# M4.18.9E — VM Boot Results

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Date:** 2026-12-07
**Verdict:** **PASS** — the M4.18.9D kernel booted a real VMware VM, executed
userspace checks, and powered itself off cleanly.

---

## 1. Scope

This report records the boot half of M4.18.9E:

- the VM that was created and the media it booted,
- the kernel identity actually observed at runtime,
- the serial-console evidence,
- the clean power-off.

Filesystem, VMware driver, namespace/cgroup, and Binder results are in the
sibling reports. No claim here is based on configuration or compilation alone.

---

## 2. Environment

| Item | Value |
|------|-------|
| VM | `m4189e-binder-test` |
| Location | `MAI/VMs/m4189e-binder-test/` |
| Virtual hardware | version 22, BIOS |
| vCPU / RAM | 2 / 4096 MB |
| Disk | 16 GB sparse SCSI on PVSCSI (`disk.vmdk`, 607-byte descriptor) |
| NIC | vmxnet3, NAT |
| CD-ROM | IDE, image-backed |
| Serial | file-backed (`serial.log`) |
| USB / sound / floppy / shared folders | disabled |
| Host | `DESKTOP-VK88JP7`, VMware Workstation, Windows 11 |

The VM was created with VMware's own tools
(`vmware-vdiskmanager.exe`, `vmrun.exe`). No existing VM was edited.

---

## 3. Boot Media

| Run | ISO | Size | SHA-256 |
|-----|-----|------|---------|
| 1 | `builds/iso/Mark-Linux-M4.18.9E-binder-smoke.iso` | 37,484,544 | `81420f85ba77f3ebb138ed5b5c54018454838bc95ba22b2b08d720a6ab597dfb` |
| 2 | `builds/iso/Mark-Linux-M4.18.9E-binder-smoke-r2.iso` | 37,484,544 | `96f95e1e7e0f9289bcb22095c496661dc9f91d6c15bbc65adfde8a0885f65e36` |

Both ISOs contain:

```
/boot/bzImage                 (13,739,008 bytes, SHA-256 dd8796cb…)
/boot/initramfs-m4189e.img    (static busybox, /init, smoke binary,
                               SquashFS-XZ and EROFS-microLZMA test images)
/boot/grub/grub.cfg
```

Run 1 is the first authorized boot. Run 2 repeats the boot with an improved
Binder harness (`BC_ENTER_LOOPER`); see `BINDER_RUNTIME_RESULTS.md` §6. Both
runs passed every check. Run 2 is the authoritative run because it removes a
driver user-error warning emitted by the run-1 harness.

---

## 4. Observed Boot Evidence

From `MAI/VMs/m4189e-binder-test/serial-run2.log`:

```text
[    0.000000] Linux version 6.6.164-leos-m4.18.9e (root@DESKTOP-VK88JP7)
               (gcc (Debian 14.2.0-19) 14.2.0, GNU ld (GNU Binutils for Debian) 2.44)
               #1 SMP PREEMPT_DYNAMIC Mon Dec  7 21:18:43 +07 2026
[    0.000000] Command line: BOOT_IMAGE=/boot/bzImage console=tty0 console=ttyS0,115200 loglevel=7 panic=10
[    0.839512] Memory: 4014032K/4193784K available (18432K kernel code, 2794K rwdata,
               6932K rodata, 2776K init, 912K bss, 179492K reserved, 0K cma-reserved)
[    0.450973] smpboot: Allowing 2 CPUs, 0 hotplug CPUs
[    0.000000] DMI: VMware, Inc. VMware Virtual Platform/440BX Desktop Reference Platform,
               BIOS 6.00 02/17/2026
```

The guest `/init` independently confirmed the same identity:

```text
M4189E: boot_start
M4189E: kernel=6.6.164-leos-m4.18.9e
M4189E: version=Linux version 6.6.164-leos-m4.18.9e (root@DESKTOP-VK88JP7) ...
M4189E: cmdline=BOOT_IMAGE=/boot/bzImage console=tty0 console=ttyS0,115200 loglevel=7 panic=10
M4189E_STEP_OK=kernel_identity
```

This is runtime execution of the exact release string built in the 9D gate. It
is not the `6.6.164-dirty` tree and not the stock ISO kernel.

---

## 5. Clean Shutdown

```text
M4189E: boot_end
M4189E_RESULT=PASS
[    5.902060] ACPI: PM: Preparing to enter system sleep state S5
[    5.905075] reboot: Power down
```

The guest powered itself off with `poweroff -f` after the final marker. VMware
recorded `softPowerOff = "TRUE"`, `cleanShutdown = "TRUE"`, and the VM process
exited. No forced stop was used.

---

## 6. Run History and Evidence Files

| Run | Result | Serial log | Size | SHA-256 |
|-----|--------|-----------|------|---------|
| 1 | PASS (Binder looper warning) | `MAI/VMs/m4189e-binder-test/serial-run1.log` | 57,621 | `cbcaf563d066ce0a61129c9d1bd65dfcd65fe1d05ffd11945e8e7526384d6f60` |
| 2 | PASS (clean) | `MAI/VMs/m4189e-binder-test/serial-run2.log` | 57,560 | `d093527ab60b4a9945b820a03419ba56497b35601c5604e613fc22546752461c` |

Copies are preserved under `docs/M4.18/M4.18.9E/logs/`.

---

## 7. What This Proves and Does Not Prove

**Proved:**

- The built `bzImage` boots in a real VMware VM under BIOS.
- The configured kernel command line and serial console work.
- The guest reaches userspace, runs every planned check, and powers off.
- The kernel release observed at runtime is `6.6.164-leos-m4.18.9e`.

**Not proved by this report:**

- That a LEOS live ISO with this kernel boots (phase 2 was not executed; see
  `EVIDENCE_AND_CLEANUP.md` §7).
- That Wayland/Hyprland or any graphical userspace works.
- Network connectivity (only driver/link probe is covered).
- Android userspace behavior.

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Was a new disposable VM created? | **YES** |
| Did the new kernel boot? | **YES — runtime identity matches** |
| Did it reach userspace? | **YES — `/init` markers present** |
| Did it power off cleanly? | **YES — ACPI S5** |
| Were existing VMs/ISOs modified? | **NO** |
| Is the boot reproducible? | **YES — two consecutive runs passed** |

**Boot result: PASS.**
