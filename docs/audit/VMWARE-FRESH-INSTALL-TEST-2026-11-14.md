# VMware Fresh Install Test — Mark Linux 2026-11-14

**Status: BLOCKED at Phase E (keyboard input into guest OS not forwardable via VMware native console)**

**Project:** Mark Linux 0.0.1_dev, build `1101126_1`  
**ISO:** `tools\marklinux-new.iso`, 1,910,718,464 bytes, SHA-256 `29017c0d2b978433d3c60cee0e56e2743ec7d1d4165e97cc2644dd7dc4901558` (byte-identical to `builds\iso\marklinux-0.0.1_dev_1101126_1-x86_64.iso`)  
**Test VM:** `MarkLinux installer test` (new VM, fresh 100 GB VMDK)

---

## Phase A — Existing VM Inspection (VERIFIED, read-only)

| Item | Value |
|------|-------|
| VMX path | `tools\marklinux-install-test.vmx` |
| Running state | 0 VMs running |
| Snapshots | 1: `Install-Test-Baseline-20261114` (`marklinux-install-test-Snapshot1.vmsn`) |
| Base disk | `tools\marklinux-install-test.vmdk` (6,713,507,840 B logical, `parentCID=ffffffff`, no parent) |
| Active redo delta | `tools\marklinux-install-test-000002.vmdk` (5,308,416 B, parent = base disk) |
| Firmware | EFI |
| vCPU/RAM | 8 / 16 GB |
| NIC | NAT e1000 |
| CD-ROM | `tools\marklinux-new.iso` (verified SHA-256) + stale `I:\linux.iso` |
| VNC | Enabled on port 5901 (this was the keyboard-abort path) |

**Sharing verification (VERIFIED):** None of the target VM's VMDK/snapshot files are referenced by any other VMX. Separate VMs intact: `Clone of MarkLinux installer test` (uses `marklinux-install-test-cl1.vmdk`), `krlmrk` (uses `Other Linux 6.x kernel 64-bit-cl1.vmdk`), `Other Linux 6.x kernel 64-bit` (uses split `.vmdk`/`.s001-017`).

---

## Phase B — Old VM Removal (VERIFIED COMPLETE)

VM was not running. All 8 existing target-VM files deleted, then the 1 leftover `.scoreboard` deleted. No file matching `marklinux-install-test*` remains in `tools/`.

**Deleted (target VM only):**
- `marklinux-install-test.vmx`, `.vmdk`, `-000002.vmdk`, `-Snapshot1.vmsn`, `.vmsd`, `.nvram`, `.vmxf`
- `marklinux-install-test-0/1/2.scoreboard`, `marklinux-install-test.scoreboard`

**Protected (NOT touched):**
- `tools\marklinux-new.iso` (ISO preserved)
- `tools\Clone\` (separate VM)
- `tools\krlmrk.*` (separate VM)
- `tools\Other Linux 6.x kernel 64-bit*` (separate VM)
- `tools\wsl-build\` (build tooling)
- All source code under `H:\LinuxOSbykrlmrk`
- Audit/development reports under `docs\`

---

## Phase C — New VM Creation (VERIFIED COMPLETE)

New VM created at `tools\marklinux-install-test.vmx` with:
- `displayName = "MarkLinux installer test"`
- `firmware = "efi"`, `virtualHW.version = "22"`
- `numvcpus = "8"`, `memsize = "16384"` (8 vCPU / 16 GB RAM)
- `scsi0.virtualDev = "lsilogic"`, `scsi0:0.fileName = "marklinux-install-test.vmdk"` (new 100 GB sparse VMDK, created via `vmware-vdiskmanager.exe -c -s 100GB -a lsilogic -t 1`)
- CD-ROM `sata0:0` / `sata3:29` → `tools\marklinux-new.iso` (verified ISO, no stale `I:\linux.iso`)
- `RemoteDisplay.vnc.enabled = "FALSE"` (VNC disabled to avoid keyboard-abort path)
- `ethernet0.connectionType = "nat"` (NAT)
- No physical-disk passthrough (only the new test VMDK as writable target)

---

## Phase D — Keyboard Input Investigation (BLOCKED)

**Problem carried over from prior session:** VMware native console accepts **pointer input** (click works; click on VM console area confirmed focused) but **keyboard input is not forwarded into the guest OS** during the Mark Linux Initial Setup live environment.

**Methods attempted (all failed to reach guest OS):**
| Method | Result |
|--------|--------|
| `computer_use` `type_text` `delivery_mode='background'` | PostMessage to VMware host process; guest did not receive it |
| `computer_use` `type_text` `delivery_mode='foreground'` (SendInput) | Reported OK by tool, but guest screen unchanged |
| `computer_use` `key` `delivery_mode='background'` | PostMessage; guest did not receive it |
| `computer_use` `key` `delivery_mode='foreground'` (SendInput) | Reported OK by tool, but guest screen unchanged |

**Root cause:** `computer_use` drives the Windows host desktop (VMware Workstation process). It can click/type into the VMware window chrome on the host, but cannot forward keyboard keys into the guest OS console because VMware Tools is not installed/running inside the Mark Linux Initial Setup guest (no virtio keyboard/USB input forwarding). There is no serial console or SSH path available in the Initial Setup environment.

**Verification result:** Screen remained unchanged after every input attempt (`screen unchanged since previous capture`). The timezone prompt `Please enter the new timezone name or number...` never received "UTC" or Enter.

**Decision per task policy:** "If keyboard still fails, stop and report BLOCKED." Installation cannot proceed because the GUI installer requires typing `ERASE` to confirm destructive disk operations, and that confirmation cannot be entered.

---

## Phase E — Installation Test (NOT TESTED — BLOCKED)

Not attempted. The GUI installer cannot be driven without keyboard input:
- Cannot type timezone / locale / keyboard layout
- Cannot type `ERASE` confirmation (installer safety gate — correctly not bypassed)
- Cannot enter account password
- Cannot proceed through the installer wizard

**No destructive operation was performed.** The fresh 100 GB VMDK remains untouched (blank, never written to). No host physical disk was exposed as an install target.

---

## Phase F — First Boot Verification (NOT TESTED)

Not attempted. No installation was performed, so there is no installed VMDK to boot from. UEFI boot, login screen, Hyprland desktop, LEOS Shell, system services, Settings, Control Center, Store, mouse interaction, terminal, and network connectivity are all **NOT TESTED**.

---

## Phase G — Report (this file)

**Report path:** `H:\LinuxOSbykrlmrk\docs\audit\VMWARE-FRESH-INSTALL-TEST-2026-11-14.md`

### Acceptance criteria status

| Criterion | Status |
|-----------|--------|
| Old designated VM removed | VERIFIED |
| No unrelated VM or source files affected | VERIFIED |
| New VMware VM created | VERIFIED |
| Latest verified ISO boots | VERIFIED (live Initial Setup screen reached) |
| Keyboard input works | **BLOCKED** (pointer works; keyboard not forwarded to guest) |
| GUI installer runs | NOT TESTED (cannot drive without keyboard) |
| Fresh VMDK installation succeeds | NOT TESTED (blocked) |
| First boot succeeds | NOT TESTED (blocked) |
| Desktop verification completed | NOT TESTED (blocked) |
| Test report written | VERIFIED (this file) |

### Known issues
- VMware Workstation native console does not forward keyboard input into the Mark Linux Initial Setup guest when VMware Tools is absent inside the guest.
- `computer_use` (host desktop automation) cannot reach past the VMware host process into the guest console.
- The live ISO itself boots and displays the Initial Setup screen (ISO is functional); the blocker is purely input-forwarding into the guest.

### Remaining work (requires user decision)
To complete the end-to-end install test, one of the following is needed:
1. A keyboard-capable guest path: serial console, SSH into the live environment, or VMware Tools installed inside the guest so host keyboard input is forwarded.
2. A different VNC/remote-console configuration that accepts keyboard events (the prior VNC attempt aborted the VMware VNC server on key events).
3. Manual user interaction at the physical console.

No part of this report claims a passing installation or first-boot result. The task remains **BLOCKED** at the keyboard-input gate until one of the above is resolved.
