# MARK LINUX — FIXED6 RUNTIME TEST REPORT

**Test Date:** 2026-11-15  
**ISO Under Test:** `marklinux-0.0.2_dev_201126_2-fixed6.iso`  
**ISO Path:** `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_2-fixed6.iso`  
**Expected SHA-256:** `191b6665cc0ed5bff07fad2ebb9fbff9318dc5e5b748fa29c96ab37aa1362574`  
**VM Name:** `marklinux-install-test`  
**VM Path:** `H:\LinuxOSbykrlmrk\tools\marklinux-install-test.vmx`

---

## 1. PRE-TEST VERIFICATION

### 1.1 ISO Integrity
| Check | Result | Evidence |
|---|---|---|
| File exists | ✅ PASS | `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_2-fixed6.iso` (1.8 GB) |
| SHA-256 match | ✅ PASS | `191b6665cc0ed5bff07fad2ebb9fbff9318dc5e5b748fa29c96ab37aa1362574` |

### 1.2 VM Configuration (Current State)
| Parameter | Value | Source |
|---|---|---|
| VM Name | `marklinux-install-test` | `.vmx` |
| Firmware | **UEFI** (`firmware = "efi"`) | `.vmx` line `firmware = "efi"` |
| CD-ROM 1 (sata0:0) | `marklinux-0.0.2_dev_201126_2-x86_64.iso` (OLD) | `.vmx` line `sata0:0.fileName` |
| CD-ROM 2 (sata3:29) | `marklinux-new.iso` (OLD reference) | `.vmx` line `sata3:29.fileName` |
| Display Name | `MarkLinux installer test` | `.vmx` line `displayName` |
| Guest OS | `other6xlinux-64` | `.vmx` line `guestOS` |
| Memory | 16384 MB | `.vmx` line `memsize` |
| vCPUs | 8 (2 cores/socket) | `.vmx` lines `numvcpus`, `cpuid.coresPerSocket` |

**⚠️ ISSUE:** VM currently has **OLD ISOs** attached, not Fixed6. Must be updated before test.

### 1.3 Currently Running VM
- A different VM is running: `H:\LinuxOSbykrlmrk\tests\testx2\Other Linux 6.x kernel 64-bitlegacy.vmx`
- `marklinux-install-test` is **powered off** (not in running VM list)

---

## 2. REQUIRED PRE-TEST SETUP (MANUAL)

**USER MUST PERFORM THESE STEPS IN VMWARE WORKSTATION GUI:**

### Step A: Update VM to Fixed6 ISO
1. Open **VMware Workstation**
2. Open VM: `File` → `Open` → `H:\LinuxOSbykrlmrk\tools\marklinux-install-test.vmx`
3. Go to **VM** → **Settings** → **CD/DVD (SATA)**
4. **Disconnect** both existing CD-ROMs:
   - `SATA 0:0` (currently `marklinux-0.0.2_dev_201126_2-x86_64.iso`)
   - `SATA 3:29` (currently `marklinux-new.iso`)
5. **Add** new CD/DVD:
   - `Use ISO image file` → Browse to `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_2-fixed6.iso`
   - **Connect at power on** = ✅
6. Ensure **CD/DVD is first in boot order**:
   - `VM` → `Settings` → `Options` → `Boot Options` → Move `CD-ROM Drive` to top

### Step B: UEFI Boot Test (Current Firmware = EFI)
1. Verify **Firmware Type = UEFI** (default in current `.vmx`)
2. **Power On** VM
3. Observe boot sequence

### Step C: Legacy BIOS Test (After UEFI Test)
1. **Power Off** VM completely
2. **VM** → **Settings** → **Options** → **Advanced** → **Firmware Type** → **BIOS**
3. **Power On** VM
4. Observe boot sequence

---

## 3. TEST EXECUTION TEMPLATE

**USER: Fill in results during/after each test.**

### TEST 1: UEFI BOOT (firmware = efi)

| Phase | Expected | Result | Notes |
|---|---|---|---|
| VMware POST | UEFI firmware loads | ☐ PASS / ☐ FAIL | |
| EFI Boot Entry | `BOOTx64.EFI` executed | ☐ PASS / ☐ FAIL | Should see GRUB menu |
| GRUB Menu | "Try Mark Linux" visible | ☐ PASS / ☐ FAIL | Timeout 15s |
| Kernel Load | vmlinuz-linux loads | ☐ PASS / ☐ FAIL | No error messages |
| Initramfs Load | initramfs-linux.img + amd-ucode.img | ☐ PASS / ☐ FAIL | |
| Kernel Init | kernel 7.3.4-arch1-1 starts | ☐ PASS / ☐ FAIL | |
| Initramfs /init | Busybox /init executes | ☐ PASS / ☐ FAIL | Mount ISO → mount EROFS |
| EROFS Mount | airootfs.erofs mounted | ☐ PASS / ☐ FAIL | switch_root to /usr/lib/systemd/systemd |
| systemd PID 1 | systemd starts as PID 1 | ☐ PASS / ☐ FAIL | `systemd 262.2-1-arch` |
| Userspace | Live session reaches prompt | ☐ PASS / ☐ FAIL | Auto-login as `mark` |

**UEFI Boot Result:** ☐ **PASS** / ☐ **FAIL**

**Error Log (if any):**
```
[Paste any error messages here]
```

---

### TEST 2: LEGACY BIOS BOOT (firmware = bios)

| Phase | Expected | Result | Notes |
|---|---|---|---|
| VMware POST | BIOS firmware loads | ☐ PASS / ☐ FAIL | |
| MBR Boot | isolinux.bin + isohdpfx.bin | ☐ PASS / ☐ FAIL | SYSLINUX menu |
| SYSLINUX Menu | "Try Mark Linux" visible | ☐ PASS / ☐ FAIL | Timeout 30s |
| Kernel Load | vmlinuz-linux loads | ☐ PASS / ☐ FAIL | |
| Initramfs Load | initramfs-linux.img + amd-ucode.img | ☐ PASS / ☐ FAIL | |
| Kernel Init | kernel 7.3.4-arch1-1 starts | ☐ PASS / ☐ FAIL | |
| Initramfs /init | Busybox /init executes | ☐ PASS / ☐ FAIL | Mount ISO → mount EROFS |
| EROFS Mount | airootfs.erofs mounted | ☐ PASS / ☐ FAIL | switch_root to /usr/lib/systemd/systemd |
| systemd PID 1 | systemd starts as PID 1 | ☐ PASS / ☐ FAIL | |
| Userspace | Live session reaches prompt | ☐ PASS / ☐ FAIL | Auto-login as `mark` |

**Legacy BIOS Boot Result:** ☐ **PASS** / ☐ **FAIL**

**Error Log (if any):**
```
[Paste any error messages here]
```

---

### TEST 3: LIVE SESSION VALIDATION (If Either Boot Succeeds)

| Check | Command | Expected | Result |
|---|---|---|---|
| Root user unlock | `passwd root` | Set password, then `su -` | ☐ PASS / ☐ FAIL |
| systemd status | `systemctl status` | Running, no failed units | ☐ PASS / ☐ FAIL |
| Root FS mounted | `findmnt /` | EROFS on /run/archiso/airootfs | ☐ PASS / ☐ FAIL |
| systemd version | `systemd --version` | 262.2-1-arch | ☐ PASS / ☐ FAIL |
| Network | `ip a` / `nmcli` | Interface up | ☐ PASS / ☐ FAIL |
| Hyprland available | `which Hyprland` | /usr/bin/Hyprland | ☐ PASS / ☐ FAIL |
| Desktop apps | `which mark-settings` etc. | All 7 apps present | ☐ PASS / ☐ FAIL |

---

## 4. KNOWN FIXED6 IMPROVEMENTS (Static Validation)

| Item | Fixed in Fixed6? | Notes |
|---|---|---|
| Initramfs /init script | ✅ YES | busybox + 4 kernel modules (erofs, overlay, loop, isofs) |
| `init=` kernel param removed | ✅ YES | Both GRUB and SYSLINUX |
| UEFI BOOTx64.EFI | ✅ YES | `grub-mkstandalone` 12.6 MB |
| UEFI BOOTIA32.EFI | ✅ YES | `grub-mkstandalone` 12.4 MB |
| Legacy isohdpfx.bin | ✅ YES | Hybrid MBR included |
| Kernel paths correct | ✅ YES | `/marklinux/boot/x86_64/` |
| `archisosearchuuid` param | ✅ YES | Matches reference ISO |

**Missing from Fixed6 vs Reference ISO:**
- `/boot/2026-11-14-08-43-04-00.uuid` file
- `/boot/grub/grubenv`, `/boot/grub/loopback.cfg`
- `/marklinux/grubenv`, `/marklinux/x86_64/airootfs.sha512`
- GRUB EFI embedded config only has `search + configfile`, not full menu

---

## 5. FINAL TEST SUMMARY

| Test | Result | Evidence |
|---|---|---|
| ISO SHA-256 | ☐ PASS / ☐ FAIL | |
| VM Config Updated | ☐ PASS / ☐ FAIL | |
| **UEFI Boot** | ☐ **PASS** / ☐ **FAIL** / ☐ **NOT TESTED** | |
| **Legacy BIOS Boot** | ☐ **PASS** / ☐ **FAIL** / ☐ **NOT TESTED** | |
| Kernel Init | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |
| Initramfs /init | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |
| EROFS Mount | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |
| systemd PID 1 | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |
| Live Session | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |
| systemd Services | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |
| Desktop Apps | ☐ PASS / ☐ FAIL / ☐ NOT TESTED | |

---

## 6. ERROR LOG (Consolidated)

```
[UEFI ERRORS]
[Paste UEFI boot errors here]

[LEGACY BIOS ERRORS]
[Paste Legacy BIOS boot errors here]

[KERNEL PANIC / INITRAMFS ERRORS]
[Paste kernel/initramfs errors here]

[SYSTEMD ERRORS]
[Paste systemd errors here]

[LIVE SESSION ERRORS]
[Paste live session errors here]
```

---

## 7. NEXT STEPS BASED ON RESULTS

### If BOTH UEFI and Legacy PASS:
- ✅ Fixed6 is bootable on both firmware modes
- Proceed to installer testing
- Consider adding missing metadata files (uuid, grubenv, sha512) for polish

### If UEFI FAILS:
- Check: GRUB EFI binary loads? (should see "GRUB" text)
- Check: `grub.cfg` loaded from `/boot/grub/grub.cfg`?
- Check: Kernel path `/marklinux/boot/x86_64/vmlinuz-linux` correct?
- Likely fix: Improve GRUB EFI embedded config or add missing modules

### If Legacy BIOS FAILS:
- Check: SYSLINUX menu appears?
- Check: `isolinux.bin` + `isohdpfx.bin` present?
- Check: Kernel params `archisobasedir=marklinux archisosearchuuid=...` correct?
- Likely fix: Verify `isohdpfx.bin` in MBR, UUID file present

### If KERNEL PANIC "No working init":
- Initramfs `/init` not executing → verify busybox symlinks
- EROFS mount failing → check loop device setup in `/init`
- `switch_root` failing → verify `/usr/lib/systemd/systemd` exists in EROFS

---

## 8. REPORT COMPLETION

**Tester:** _________________________  
**Date Completed:** _________________________  
**Overall Result:** ☐ **PASS** (Both firmware modes boot to live session) / ☐ **PARTIAL** (One mode works) / ☐ **FAIL** (Neither works)

**Notes for Fixed7:**
```
[Write any observations for next ISO iteration here]
```

---

**END OF FIXED6 RUNTIME TEST REPORT**

*This report must be filled during/after manual VMware GUI testing. Static validation alone is NOT sufficient for PASS.*