#!/bin/bash
set -e

objdump -d /tmp/m4143327_audit/initramfs_root/bin/switch_root > /tmp/m4143327_audit/switch_root.dis 2>&1

echo "=== Full disassembly 0x2c00-0x2cd0 (fork to exit) ==="
objdump -d --start-address=0x2c00 --stop-address=0x2cd0 /tmp/m4143327_audit/initramfs_root/bin/switch_root

echo ""
echo "=== Full disassembly 0x2560-0x25b0 (execv area) ==="
objdump -d --start-address=0x2560 --stop-address=0x25b0 /tmp/m4143327_audit/initramfs_root/bin/switch_root

echo ""
echo "=== switch_root: does parent exit with 0 or 1? ==="
# Look for 'mov \$0x0,%edi' or similar before exit@plt in parent path
grep -B5 "call.*2240 <exit@plt>" /tmp/m4143327_audit/switch_root.dis | head -30
