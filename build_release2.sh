#!/bin/bash
set -e
cd /mnt/h/LinuxOSbykrlmrk
export PATH="/root/.cargo/bin:$PATH"
cargo build --release -p mark-recovery-usb 2>&1 | tail -3
echo "BUILD_DONE"
