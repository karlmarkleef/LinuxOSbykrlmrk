#!/bin/bash
set -e

objdump -d /tmp/m4143327_final/initramfs_root/bin/switch_root > /tmp/m4143327_final/switch_root.dis 2>&1

echo "=== Child path after fork (0x2c82-0x2cb9) ==="
objdump -d --start-address=0x2c82 --stop-address=0x2cb9 /tmp/m4143327_final/initramfs_root/bin/switch_root

echo ""
echo "=== Full flow around fork ==="
objdump -d --start-address=0x2c00 --stop-address=0x2cb9 /tmp/m4143327_final/initramfs_root/bin/switch_root

echo ""
echo "=== Check: does child ever reach execv? ==="
# Look for execv@plt call in child path (after 0x2c82)
grep -A2 -B2 "call.*2270 <execv@plt>" /tmp/m4143327_final/switch_root.dis

echo ""
echo "=== All exit@plt calls ==="
grep "call.*2240 <exit@plt>" /tmp/m4143327_final/switch_root.dis

echo ""
echo "=== All _exit@plt calls ==="
grep "call.*2050 <_exit@plt>" /tmp/m4143327_final/switch_root.dis
