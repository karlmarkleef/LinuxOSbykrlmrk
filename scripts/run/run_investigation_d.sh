#!/bin/bash
set -e

echo "============================================"
echo "INVESTIGATION D - Kernel Provenance"
echo "============================================"

echo ""
echo "=== Build host OS ==="
cat /etc/os-release | head -5

echo ""
echo "=== Is /boot/vmlinuz-linux present on build host? ==="
ls -la /boot/vmlinuz-linux 2>&1 || echo "NOT FOUND"

echo ""
echo "=== All vmlinuz files on build host ==="
find /boot -name "vmlinuz*" 2>/dev/null || echo "None found in /boot"

echo ""
echo "=== Build scripts ==="
ls -la /mnt/h/LinuxOSbykrlmrk/scripts/build/build_recovery2.sh 2>&1
ls -la /mnt/h/LinuxOSbykrlmrk/scripts/build/build_iso2.sh 2>&1

echo ""
echo "=== build_recovery2.sh content ==="
cat /mnt/h/LinuxOSbykrlmrk/scripts/build/build_recovery2.sh

echo ""
echo "=== build_iso2.sh content ==="
cat /mnt/h/LinuxOSbykrlmrk/scripts/build/build_iso2.sh

echo ""
echo "=== Source: kernel.rs kernel acquisition ==="
grep -n "vmlinuz\|kernel.*copy\|kernel.*find\|initramfs_path\|recovery_initramfs" /mnt/h/LinuxOSbykrlmrk/core/mark-recovery-usb/src/kernel.rs | head -30

echo ""
echo "=== Source: main.rs kernel artifacts ==="
grep -n "initramfs_path\|recovery_initramfs\|copy_kernel_artifacts\|artifacts" /mnt/h/LinuxOSbykrlmrk/core/mark-recovery-usb/src/main.rs | head -30

echo ""
echo "=== Source: iso.rs kernel and initramfs handling ==="
grep -n "vmlinuz\|initramfs\|kernel_src\|initramfs_src\|kernel_dst\|initramfs_dst\|copy.*kernel\|copy.*initramfs" /mnt/h/LinuxOSbykrlmrk/core/mark-recovery-usb/src/iso.rs | head -30

echo ""
echo "=== All ISOs with timestamps ==="
ls -la --time-style=full-iso /mnt/h/LinuxOSbykrlmrk/builds/iso/

echo ""
echo "=== Recovery USB build artifacts ==="
ls -la --time-style=full-iso /mnt/h/LinuxOSbykrlmrk/build/recovery-usb/ 2>&1
ls -la --time-style=full-iso /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final/ 2>&1

echo ""
echo "=== Source: kernel.rs copy_kernel_artifacts signature ==="
grep -n "fn copy_kernel_artifacts\|fn generate_recovery_initramfs\|initramfs_src\|initramfs_dst" /mnt/h/LinuxOSbykrlmrk/core/mark-recovery-usb/src/kernel.rs | head -20

echo ""
echo "=== Source: main.rs copy_kernel_artifacts call ==="
grep -n "copy_kernel_artifacts" /mnt/h/LinuxOSbykrlmrk/core/mark-recovery-usb/src/main.rs

echo ""
echo "=== DONE ==="
