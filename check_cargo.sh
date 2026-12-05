#!/bin/bash
set -e
cd /mnt/h/LinuxOSbykrlmrk
echo "=== cargo check ==="
cargo check -p mark-recovery-usb 2>&1 | grep -E "^error" || echo "No errors found"
echo "=== Done ==="
