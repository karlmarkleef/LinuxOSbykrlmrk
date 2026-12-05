#!/bin/bash
set -e

echo "=== Disassembly - looking for fork call ==="
objdump -d /tmp/m4143327_audit/initramfs_root/bin/switch_root > /tmp/m4143327_audit/switch_root.dis 2>&1

echo "=== Lines with 'fork' ==="
grep -n "fork" /tmp/m4143327_audit/switch_root.dis | head -20

echo ""
echo "=== Lines with 'call' and plt ==="
grep "call.*@plt" /tmp/m4143327_audit/switch_root.dis | head -60

echo ""
echo "=== Full disassembly around fork@plt reference ==="
grep -B5 -A5 "fork@plt" /tmp/m4143327_audit/switch_root.dis | head -40

echo ""
echo "=== All call instructions ==="
grep "call" /tmp/m4143327_audit/switch_root.dis | head -80
