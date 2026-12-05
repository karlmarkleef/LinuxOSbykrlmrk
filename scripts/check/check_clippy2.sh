#!/bin/bash
set -e
cd /mnt/h/LinuxOSbykrlmrk
cargo clippy -p mark-recovery-usb 2>&1 | grep -E "^error" || echo "NO CLIPPY ERRORS"
echo "CLIPPY_DONE"
