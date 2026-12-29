# M4.18.9E — VMware Driver Runtime Results

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Kernel:** `6.6.164-leos-m4.18.9e`
**Date:** 2026-12-07
**Verdict:** **PASS with one partial** — vmwgfx/DRM, vmxnet3, PVSCSI, and
vmmouse all probed and initialized. Kernel framebuffer console works; the
userspace `/dev/fb0` node is absent because `CONFIG_FB_DEVICE` is not set.

---

## 1. Evidence Source

All excerpts are from `MAI/VMs/m4189e-binder-test/serial-run2.log`, captured
from the guest's own `dmesg` between the `M4189E_DMESG_BEGIN` and
`M4189E_DMESG_END` markers, plus the driver checks in `/init`.

---

## 2. vmwgfx / DRM

Observed:

```text
[    3.192089] vmwgfx 0000:00:0f.0: vgaarb: deactivate vga console
[    3.202722] vmwgfx 0000:00:0f.0: [drm] Running on SVGA version 2.
[    3.267273] [drm] Initialized vmwgfx 2.20.0 20211206 for 0000:00:0f.0 on minor 0
[    3.292402] fbcon: vmwgfxdrmfb (fb0) is primary device
[    3.319866] vmwgfx 0000:00:0f.0: [drm] fb0: vmwgfxdrmfb frame buffer device
```

Guest check:

```text
dmesg | grep -qi vmwgfx
[ -e /dev/dri/card0 ]
M4189E_STEP_OK=vmwgfx
```

The DRM device node `/dev/dri/card0` existed, so the check passed on the device
node, not just on a log string. `fbcon` bound to `vmwgfxdrmfb` and registered
`fb0` as the primary framebuffer.

### 2.1 The `/dev/fb0` finding

The guest also recorded:

```text
M4189E: fb0=absent
```

The kernel registered the framebuffer (`fb0: vmwgfxdrmfb`) but no `/dev/fb0`
character device was created because `CONFIG_FB_DEVICE` is **not set** in the
validated config (`# CONFIG_FB_DEVICE is not set`). This is consistent with the
9D diff: `DRM_FBDEV_EMULATION` selects `FB_CORE`, not the fbdev device node.

Impact:

- Kernel framebuffer console and fbcon work (proved by the `fbcon:` line).
- Userspace programs that insist on `/dev/fb0` will not find it.
- LEOS uses DRM/KMS through the compositor, so this is not a boot blocker, but
  it is a real limitation and is not reported as a full pass.

This was not counted as a failure by `/init` because `/dev/fb0` was never a
required acceptance item; the milestone required `DRM_VMWGFX`,
`DRM_FBDEV_EMULATION`, and `FRAMEBUFFER_CONSOLE`, all of which are present and
active.

---

## 3. vmxnet3

Observed:

```text
[    3.412976] VMware vmxnet3 virtual NIC driver - version 1.7.0.0-k-NAPI
[    3.424743] vmxnet3 0000:0b:00.0: # of Tx queues : 2, # of Rx queues : 2
[    3.429236] vmxnet3 0000:0b:00.0 eth0: NIC Link is Up 10000 Mbps
```

Guest check:

```text
dmesg | grep -qi vmxnet3
M4189E: netdev=eth0
M4189E_STEP_OK=vmxnet3
```

The paravirtual NIC probed, created `eth0`, and reported link up. No DHCP
client, IP address, or packet transfer was configured in the initramfs, so
**connectivity is not proved** — only driver probe and link state are.

---

## 4. PVSCSI

Observed:

```text
[    3.330645] VMware PVSCSI driver - version 1.0.7.0-k
[    3.343000] vmw_pvscsi: using MSI-X
[    3.344457] scsi host0: VMware PVSCSI storage adapter rev 2, req/cmp/msg rings: 32/32/1 pages, cmd_per_lun=254
[    3.352010] vmw_pvscsi 0000:03:00.0: VMware PVSCSI rev 2 host #0
```

Guest check:

```text
dmesg | grep -qi pvscsi
M4189E: blockdevs=loop0 loop1 loop2 loop3 loop4 loop5 loop6 loop7 sda sr0
M4189E_STEP_OK=pvscsi
```

The PVSCSI adapter initialized with MSI-X, `sda` (the 16 GB virtual disk) and
`sr0` (the CD-ROM) were enumerated. This exercises the `VMWARE_PVSCSI` symbol
added in 9D at runtime.

---

## 5. vmmouse

Observed:

```text
[    3.478967] input: VirtualPS/2 VMware VMMouse as /devices/platform/i8042/serio1/input/input4
[    3.486969] input: VirtualPS/2 VMware VMMouse as /devices/platform/i8042/serio1/input/input3
```

Guest check:

```text
dmesg | grep -qi vmmouse
M4189E_STEP_OK=vmmouse
```

Two input devices with the VMMouse name were registered. The absolute-pointer
behavior itself was not exercised by a graphical client; this is probe-level
evidence.

---

## 6. Non-Fatal Warnings

| Message | Meaning | Impact |
|---------|---------|--------|
| `pci 0000:00:15.6: bridge window [io size 0x1000]: failed to assign` (and 15.7, 16.5, 16.6, 16.7) | PCIe root-port bridge I/O window assignment warnings in this VM topology | No device failed; vmwgfx, vmxnet3, and PVSCSI all initialized |
| `platform regulatory.0: Direct firmware load for regulatory.db failed with error -2` | No wireless regulatory database in the initramfs; cfg80211 built in | No wireless device in this VM; not relevant to boot or Binder |
| `ACPI: _OSC evaluation for CPUs failed, trying _PDC` | ACPI fallback path in VMware firmware | Harmless; 2 CPUs online |

These are recorded so the PASS is not presented as a warning-free boot.

---

## 7. Results

| Check | Marker | Result | Level |
|-------|--------|--------|-------|
| vmwgfx probe + `/dev/dri/card0` | `vmwgfx` | **PASS** | runtime device node |
| DRM fbdev + fbcon | — | **PARTIAL** | fbcon bound; `/dev/fb0` node absent |
| vmxnet3 probe + `eth0` link | `vmxnet3` | **PASS** | probe/link only |
| Network connectivity | — | **NOT TESTED** | no IP configured |
| PVSCSI probe + `sda`/`sr0` | `pvscsi` | **PASS** | runtime block devices |
| vmmouse probe | `vmmouse` | **PASS** | probe only |
| Absolute pointer motion | — | **NOT TESTED** | no GUI input test |

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Did vmwgfx initialize and expose a DRM node? | **YES — runtime** |
| Did the kernel framebuffer console bind? | **YES — runtime** |
| Is `/dev/fb0` available to userspace? | **NO — `FB_DEVICE` not set** |
| Did vmxnet3 probe and link up? | **YES — runtime** |
| Is network connectivity proved? | **NO — not tested** |
| Did PVSCSI probe and enumerate disks? | **YES — runtime** |
| Did vmmouse probe? | **YES — runtime** |

**VMware driver runtime result: PASS at probe/device level, with the fbdev
userspace node and connectivity explicitly unproven.**
