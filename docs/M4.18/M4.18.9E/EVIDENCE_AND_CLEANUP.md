# M4.18.9E — Evidence, Test Inventory, and Cleanup

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Date:** 2026-12-07
**Verdict:** **COMPLETE for the authorized disposable-VM scope.** The LEOS
live-ISO boot with this kernel (phase 2) was **not executed** and remains the
next integration gate.

---

## 1. Artifacts Produced

### 1.1 Kernel

| Artifact | Path | Size | SHA-256 |
|----------|------|------|---------|
| bzImage | `kernel/build/m4.18.9e/bzImage` | 13,739,008 | `dd8796cbd08710ff6fc1cf18b3874be6c9078d4041784161b5682f908d2aabda` |
| vmlinux | `kernel/build/m4.18.9e/vmlinux` | 51,705,640 | `8c2dc4d38f998e6b356d2d813c05d59a45b2066e5b0953be38dbe993c2e6249a` |
| System.map | `kernel/build/m4.18.9e/System.map` | 7,688,254 | `c78cb63f7185ca489314d3124643d004cc5f804175c2107ad38d543322dedd11` |
| Build config | `kernel/build/m4.18.9e/config.build` | 141,857 | `bba5591ccd9d1d652c3cc002c2337b3a16e86495e32fa92629c9b6348ef49e0d` |
| Release | `kernel/build/m4.18.9e/kernel.release` | 22 | `6.6.164-leos-m4.18.9e` |
| Modules | `kernel/build/m4.18.9e/modules-lib/` | 9 modules | vermagic matches |

`config.build` is byte-identical to the 9D validated config. Release and source
identity are recorded in `kernel/build/m4.18.9e/SOURCE.txt`.

### 1.2 Boot media

| Artifact | Size | SHA-256 |
|----------|------|---------|
| `builds/iso/Mark-Linux-M4.18.9E-binder-smoke.iso` (run 1) | 37,484,544 | `81420f85ba77f3ebb138ed5b5c54018454838bc95ba22b2b08d720a6ab597dfb` |
| `builds/iso/Mark-Linux-M4.18.9E-binder-smoke-r2.iso` (run 2) | 37,484,544 | `96f95e1e7e0f9289bcb22095c496661dc9f91d6c15bbc65adfde8a0885f65e36` |
| `builds/iso/Mark-Linux-M4.18.9E-leos-kernel-test.iso` (phase 2, 2026-12-07) | 2,166,712,320 | `330a00c04ee1566f61b7f2695e3ab36061f99df05c78d7c57c231ab1118bfe3b` |

### 1.3 VM

| Item | Value |
|------|-------|
| Directory | `MAI/VMs/m4189e-binder-test/` |
| VMX | `m4189e-binder-test.vmx` |
| Disk | `disk.vmdk` (16 GB sparse, 607-byte descriptor) |
| Disk usage on H: | 2.7 MB (sparse) |
| Power state | powered off |
| Guest-initiated shutdown | yes (`softPowerOff = "TRUE"`) |

### 1.4 Logs

| Log | Size | SHA-256 |
|-----|------|---------|
| `MAI/VMs/m4189e-binder-test/serial-run1.log` | 57,621 | `cbcaf563d066ce0a61129c9d1bd65dfcd65fe1d05ffd11945e8e7526384d6f60` |
| `MAI/VMs/m4189e-binder-test/serial-run2.log` | 57,560 | `d093527ab60b4a9945b820a03419ba56497b35601c5604e613fc22546752461c` |
| `docs/M4.18/M4.18.9E/logs/serial-run1.log` | copy | same |
| `docs/M4.18/M4.18.9E/logs/serial-run2.log` | copy | same |

Run 2 is authoritative. Run 1 is retained because it is the first boot and
because it documents the harness warning that run 2 fixed.

---

## 2. Test Inventory

Canonical runtime inventory for M4.18.9E; totals are not adjusted after the
fact.

### 2.1 Kernel/initramfs steps

Command: boot the test ISO in `m4189e-binder-test` and run `/init`.

| # | Step | Result |
|---|------|--------|
| 1 | `kernel_identity` | PASS |
| 2 | `squashfs_xz` | PASS |
| 3 | `erofs_lzma` | PASS |
| 4 | `overlayfs` | PASS |
| 5 | `user_namespace` | PASS |
| 6 | `mount_namespace` | PASS |
| 7 | `cgroup2_memcg` | PASS |
| 8 | `vmwgfx` | PASS |
| 9 | `vmxnet3` | PASS |
| 10 | `pvscsi` | PASS |
| 11 | `vmmouse` | PASS |
| 12 | `binderfs_mount` | PASS |
| 13 | `binder_ipc` | PASS |
| 14 | `binder_namespace` | PASS |

**14 / 14 passed, 0 failed, 0 ignored.**

### 2.2 Binder ABI operations

| # | Operation | Result |
|---|-----------|--------|
| 1 | `BINDER_VERSION` (static device) | PASS — protocol 8 |
| 2 | `BINDER_SET_CONTEXT_MGR` | PASS |
| 3 | `BC_ENTER_LOOPER` | PASS |
| 4 | Client `BC_TRANSACTION` write | PASS — 68/68 bytes |
| 5 | Server `BR_TRANSACTION` receive | PASS — code/flags/size verified |
| 6 | `BC_FREE_BUFFER` | PASS |
| 7 | `BINDER_CTL_ADD` (`leos-test`) | PASS — major 248, minor 4 |
| 8 | `BINDER_VERSION` on allocated device | PASS — protocol 8 |
| 9 | Device removal | PASS |

**9 / 9 passed, 0 failed.** `BINDER_SMOKE: SELF ok` is the aggregate marker.

### 2.3 Informational findings (not counted as passes)

| Finding | Meaning |
|---------|---------|
| `fb0=absent` | `/dev/fb0` node absent because `CONFIG_FB_DEVICE` is not set; fbcon itself is bound |
| `Seccomp: 0` | no seccomp filter was installed; seccomp filtering untested |
| PCI bridge window warnings | benign root-port I/O window messages; no device failed |
| `regulatory.db` missing | no wireless regulatory DB in initramfs; no wireless device |

### 2.4 Host Rust suite (separate, unchanged)

```bash
cargo test --lib --workspace --offline
```

Result: **0 executed** — dependency resolution requires rustc 1.92, environment
has rustc 1.85.1. The historical 149 count is not a current result. This is
independent of the kernel work and remains a M4.18.10 regression gate.

---

## 3. Run Comparison

| Item | Run 1 | Run 2 |
|------|-------|-------|
| ISO | original | r2 |
| Binder harness | no `BC_ENTER_LOOPER` | `BC_ENTER_LOOPER` |
| Kernel/FS/VMware results | all PASS | all PASS |
| Binder transaction | PASS | PASS |
| Binder driver warning | 1 (`state 10`) | none |
| Final marker | `M4189E_RESULT=PASS` | `M4189E_RESULT=PASS` |

The only source change between the two ISOs is
`tools/leos-binder-smoke/leos-binder-smoke.c` (looper state) plus the
parameterized output path in `tools/leos-test-image/build-test-iso.sh`.

---

## 4. Constraints Honored

| Constraint | Status |
|------------|--------|
| No commits or pushes | honored |
| No `git clean` / `git reset --hard` | honored |
| Existing ISOs not overwritten | honored — run 1 and r2 are new paths |
| Existing kernel artifacts unchanged | verified: `54afcb6a…`, `7e02aaf5…`, `539a13e9…`, `c8fd8cf4…` |
| Existing VMs untouched | `arch-rescue`, `m4169-leos-gui` not modified |
| No WSL/VHDX/disk/partition changes | honored |
| No EFI/GRUB/host boot changes | honored |
| No host package/service changes | honored |
| No privileged container operations | honored — no container was run |
| No `/etc/subuid`/`/etc/subgid` edits | honored |
| No large AOSP download/build | honored |

One unrelated VM (`N:\test boot\Other Linux 6.x kernel 64-bit.vmx`) was running
on the host during this work. It was not created, started, or modified by this
milestone.

---

## 5. WSL Build Workspace

The build tree is at `/var/lib/leos-kernel/m4.18.9e/` inside
`MarkLinuxBuildTools`. It can be deleted after the artifacts and logs are
accepted; nothing in it is required to reproduce the results (the source is
`v6.6.164` plus the 9D fragment). Deleting it is optional and was **not** done
automatically.

H: free space after the work: **83 GiB** (down from about 83 GiB before; the
new artifacts plus VM consume ~74 MB). No automatic resizing or cleanup was
performed.

---

## 6. Rollback

| Item | Rollback |
|------|----------|
| VM | power off (already off) and delete `MAI/VMs/m4189e-binder-test/` if the evidence copies are kept |
| Test ISOs | delete the two new `builds/iso/Mark-Linux-M4.18.9E-*` files |
| Kernel build output | delete `kernel/build/m4.18.9e/` |
| WSL build tree | delete `/var/lib/leos-kernel/m4.18.9e/` |
| Existing artifacts | nothing to roll back; unchanged |
| Host/bootloader | nothing to roll back; untouched |

Rollback was not performed because the artifacts are the milestone evidence.
The VM is disposable by design and its logs are already copied into `docs/`.

---

## 7. Phase 2 — Executed (2026-12-07) — **PASS**

The design (`DISPOSABLE_VM_DESIGN.md` §4.2) defined a conditional phase 2:
boot a **copy of the LEOS live ISO** with the new kernel.

Status: **EXECUTED — PASS** (see `PHASE_2_LEOS_ISO_BOOT_RESULTS.md`).

Consequences:

- The phase-2 boot was executed and passed (2026-12-07, 21:18:43 kernel, serial
  `serial-phase2.log`, SHA-256 `F72F6FC865D207E5C6FDE35BEF0243A7537C88855E91EFC8ECC046ABEDF85B10`).
- The LEOS live environment booted with the repaired kernel; the real initramfs,
  live root, systemd, desktop, network, and clean shutdown were exercised.
- M4.18.9F (container security and graphics integration) can now proceed to its
  authorized privileged work; phase 2 no longer blocks it.

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Is the disposable VM boot proved? | **YES** — two runs |
| Is Binder proved at runtime? | **YES** — mount, version, allocation, transaction |
| Are the filesystems proved? | **YES** — SquashFS/XZ, EROFS/microLZMA, overlay |
| Are the VMware drivers proved? | **YES at probe/device level**; fbdev node and connectivity are partial |
| Is the full namespace/container model proved? | **NO** — partial, by design |
| Is the LEOS live ISO booted with this kernel? | **YES — phase 2 executed and PASS** |
| Is M4.18.9E complete? | **YES — disposable VM scope; phase 2 PASS; container/security next** |

**M4.18.9E: COMPLETE (disposable VM), phase 2 — PASS; M4.18.9F is the next milestone.**
