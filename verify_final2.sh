#!/bin/bash
set -e
cd /tmp/m41433210_final_verify/initramfs_root

echo "=== /init handoff lines ==="
grep -n "chroot\|switch_root\|exec" init | head -20

echo ""
echo "=== chroot binary ==="
ls -la usr/sbin/chroot 2>&1 || echo "NO chroot"

echo ""
echo "=== switch_root binary ==="
ls -la bin/switch_root 2>&1 || echo "switch_root NOT present"

echo ""
echo "DONE"
