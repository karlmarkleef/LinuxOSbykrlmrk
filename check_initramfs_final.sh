cd /tmp/m4143-final-final/extract
echo "=== All files in initramfs ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | sort
echo ""
echo "=== Files with ld-linux or libc ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -i "ld-linux\|libc.so" 2>&1