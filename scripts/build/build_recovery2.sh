#!/bin/bash
set -e

cd /mnt/h/LinuxOSbykrlmrk
rm -rf /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final
./target/release/mark-recovery-usb build --kernel /boot/vmlinuz-linux --output-dir /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final --verbose 2>&1
