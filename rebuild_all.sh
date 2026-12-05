#!/bin/bash
set -e
export PATH="/root/.cargo/bin:$PATH"
cd /mnt/h/LinuxOSbykrlmrk

echo "=== Touch kernel.rs to force recompilation ==="
touch core/mark-recovery-usb/src/kernel.rs

echo ""
echo "=== cargo build --release ==="
cargo build --release -p mark-recovery-usb 2>&1 | tail -5

echo ""
echo "=== Verify /init in built binary ==="
# Check if the binary contains the new init script
strings target/release/mark-recovery-usb | grep -c "chroot . /usr/lib/systemd/systemd" || echo "chroot NOT found in binary"
strings target/release/mark-recovery-usb | grep -c "switch_root /run/archiso/airootfs" || echo "switch_root found in binary"
