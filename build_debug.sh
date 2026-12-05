#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk
rm -rf /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final
./target/release/mark-recovery-usb build --kernel /boot/vmlinuz-linux --output-dir /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final --verbose 2>&1 | grep -i "DEBUG\|initramfs\|libc\|ld-linux\|lib64\|Copying\|Copied\|Verified\|Exists after\|already exists\|ERROR\|error"