#!/bin/bash
set -e
export PATH="/root/.cargo/bin:$PATH"
cd /mnt/h/LinuxOSbykrlmrk

echo "=== Touch kernel.rs to force recompilation ==="
touch core/mark-recovery-usb/src/kernel.rs

echo ""
echo "=== cargo build --release ==="
cargo build --release -p mark-recovery-usb 2>&1 | tail -3

echo ""
echo "=== Verify binary contains chroot, not switch_root ==="
strings target/release/mark-recovery-usb | grep "chroot . /usr/lib/systemd/systemd" | head -3
echo "---"
strings target/release/mark-recovery-usb | grep "switch_root /run/archiso/airootfs" | head -3
