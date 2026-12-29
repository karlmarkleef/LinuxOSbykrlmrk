#!/bin/bash
# Build the M4.18.9E disposable-VM test ISO.
# Inputs are versioned artifacts; the output path is never overwritten.
set -euo pipefail

REPO=/mnt/h/LinuxOSbykrlmrk
OUT=$REPO/kernel/build/m4.18.9e
SMOKE=$REPO/tools/leos-binder-smoke/leos-binder-smoke
INIT_SRC=$REPO/tools/leos-test-image/init
GRUB_SRC=$REPO/tools/leos-test-image/grub.cfg
ISO=${1:-$REPO/builds/iso/Mark-Linux-M4.18.9E-binder-smoke.iso}
ROOT=/var/lib/leos-kernel/m4.18.9e/testmedia

[ -f "$OUT/bzImage" ] || { echo "missing $OUT/bzImage"; exit 1; }
[ -f "$SMOKE" ] || { echo "missing $SMOKE (run make -C tools/leos-binder-smoke)"; exit 1; }
[ -f "$ISO" ] && { echo "refusing to overwrite $ISO"; exit 1; }

echo "== PREPARE $ROOT =="
rm -rf "$ROOT"
mkdir -p "$ROOT/initramfs"/{bin,usr/bin,test,proc,sys,dev,tmp,run,etc}
mkdir -p "$ROOT/fsroot"

echo "M4189E_SQUASHFS payload" > "$ROOT/fsroot/payload.txt"
echo "M4189E_EROFS payload" >> "$ROOT/fsroot/payload.txt"

echo "== TEST IMAGES =="
mksquashfs "$ROOT/fsroot" "$ROOT/initramfs/test/squashfs-xz.sfs" \
    -noappend -comp xz -b 1M
mkfs.erofs -zlzma,109 -E ztailpacking \
    "$ROOT/initramfs/test/erofs-lzma.erofs" "$ROOT/fsroot"

echo "== INITRAMFS =="
cp /usr/bin/busybox "$ROOT/initramfs/bin/busybox"
for applet in sh mount umount cat ls dmesg uname sleep echo mkdir mknod \
              grep tr basename hostname poweroff sync unshare id test rm ln \
              chmod ip sed cut head tail wc awk find sort dirname touch cp mv; do
    ln -sf /bin/busybox "$ROOT/initramfs/bin/$applet"
done
cp "$INIT_SRC" "$ROOT/initramfs/init"
chmod 0755 "$ROOT/initramfs/init"
cp "$SMOKE" "$ROOT/initramfs/usr/bin/leos-binder-smoke"
chmod 0755 "$ROOT/initramfs/usr/bin/leos-binder-smoke"
ln -sf /proc/mounts "$ROOT/initramfs/etc/mtab"
mknod -m 600 "$ROOT/initramfs/dev/console" c 5 1

cd "$ROOT/initramfs"
find . -print0 | cpio --null -o -H newc --owner=0:0 2>/dev/null \
    | gzip -9 > "$ROOT/initramfs-m4189e.img"
cd - >/dev/null
ls -l "$ROOT/initramfs-m4189e.img"

echo "== ISO STAGE =="
mkdir -p "$ROOT/iso/boot/grub"
cp "$OUT/bzImage" "$ROOT/iso/boot/bzImage"
cp "$ROOT/initramfs-m4189e.img" "$ROOT/iso/boot/initramfs-m4189e.img"
cp "$GRUB_SRC" "$ROOT/iso/boot/grub/grub.cfg"

echo "== GRUB ISO =="
grub-mkrescue -o "$ISO" "$ROOT/iso" -- -volid M4189E

echo "== VERIFY =="
ls -l "$ISO"
sha256sum "$ISO"
isoinfo -R -i "$ISO" -f | grep -E 'bzImage|initramfs|grub.cfg'
echo "TEST_ISO_READY=$ISO"
