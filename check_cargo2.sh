#!/bin/bash
set -e
cd /mnt/h/LinuxOSbykrlmrk
cargo check -p mark-recovery-usb 2>&1 | grep -E "^error" || echo "NO ERRORS"
echo "CHECK_DONE"
