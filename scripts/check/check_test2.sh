#!/bin/bash
set -e
cd /mnt/h/LinuxOSbykrlmrk
cargo test -p mark-recovery-usb 2>&1 | grep -E "^error|test result" | tail -5
echo "TEST_DONE"
