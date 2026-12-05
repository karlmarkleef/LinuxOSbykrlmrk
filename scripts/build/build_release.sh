#!/bin/bash
export PATH="/root/.cargo/bin:$PATH"
cd /mnt/h/LinuxOSbykrlmrk
cargo build --release -p mark-recovery-usb 2>&1 | tail -5
echo "BUILD_DONE"
