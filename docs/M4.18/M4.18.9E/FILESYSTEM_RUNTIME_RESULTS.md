# M4.18.9E — Filesystem Runtime Results

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Kernel:** `6.6.164-leos-m4.18.9e`
**Date:** 2026-12-07
**Verdict:** **PASS** — SquashFS/XZ, EROFS/microLZMA, and overlayfs all mounted
and performed real I/O in the guest.

---

## 1. Test Images

The initramfs carried two purpose-built images with a known payload:

| Image | Built with | Payload |
|-------|-----------|---------|
| `/test/squashfs-xz.sfs` | `mksquashfs -comp xz -b 1M` | `M4189E_SQUASHFS payload` |
| `/test/erofs-lzma.erofs` | `mkfs.erofs -zlzma,109 -E ztailpacking` | `M4189E_EROFS payload` |

These match the codecs used by the existing ISO (SquashFS compression id 4 =
XZ) and the current build profiles (EROFS `-zlzma,109`).

---

## 2. SquashFS/XZ

Guest commands:

```sh
mount -t squashfs -o ro /test/squashfs-xz.sfs /mnt/squash
grep -q M4189E_SQUASHFS /mnt/squash/payload.txt
umount /mnt/squash
```

Observed:

```text
[    3.064528] squashfs: version 4.0 (2009/01/31) Phillip Lougher
M4189E_STEP_OK=squashfs_xz
```

The payload was read successfully. The read-only mount was cleanly unmounted.

---

## 3. EROFS/microLZMA

Guest commands:

```sh
mount -t erofs -o ro /test/erofs-lzma.erofs /mnt/erofs
grep -q M4189E_EROFS /mnt/erofs/payload.txt
umount /mnt/erofs
```

Observed:

```text
[    3.741728] erofs: (device loop0): EXPERIMENTAL MicroLZMA in use. Use at your own risk!
[    3.743915] erofs: (device loop0): mounted with root inode @ nid 37.
M4189E_STEP_OK=erofs_lzma
```

The microLZMA image mounted and its payload was read. The upstream
`EXPERIMENTAL` warning is expected for `EROFS_FS_ZIP_LZMA` and is recorded, not
hidden.

---

## 4. OverlayFS

Guest commands (simplified):

```sh
echo lower > /ovl/lower/a.txt
mount -t overlay overlay \
  -o lowerdir=/ovl/lower,upperdir=/ovl/upper,workdir=/ovl/work /ovl/merged
grep -q lower /ovl/merged/a.txt
echo upper > /ovl/merged/b.txt
test -f /ovl/upper/b.txt
```

Observed:

```text
M4189E_STEP_OK=overlayfs
```

Three independent behaviors were exercised: reading a lower-layer file through
the merged view, writing a new file, and confirming the write landed in the
upper layer. This is the exact mechanism ArchISO uses for a writable root over
a read-only image.

---

## 5. Results

| Check | Marker | Result | Evidence |
|-------|--------|--------|----------|
| SquashFS/XZ mount | `squashfs_xz` | **PASS** | mount + payload read |
| EROFS/microLZMA mount | `erofs_lzma` | **PASS** | mount + payload read + kernel message |
| Overlay read | `overlayfs` | **PASS** | lower file visible in merged |
| Overlay write | `overlayfs` | **PASS** | `b.txt` present in upperdir |

All four checks passed in both runs.

---

## 6. Limitations

- The images are minimal test filesystems, not the full LEOS `airootfs`.
- Mounting the real ISO's SquashFS or the profile's full EROFS is still part of
  the phase-2 LEOS ISO boot, which was not executed.
- No stress or large-file I/O was performed; this proves codec and mount
  correctness, not throughput.
- XZ was tested for SquashFS because the existing ISO uses it; ZSTD/LZ4/LZO
  remain disabled by design.

---

## 7. Verdict

| Question | Verdict |
|----------|---------|
| Does the kernel mount SquashFS/XZ? | **YES — runtime** |
| Does it decompress the payload? | **YES — runtime** |
| Does the kernel mount EROFS/microLZMA? | **YES — runtime** |
| Does overlayfs provide a writable merged view? | **YES — runtime** |
| Is the real LEOS root filesystem verified? | **NO — phase 2 not executed** |

**Filesystem runtime result: PASS for the tested images.**
