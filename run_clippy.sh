#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk
cargo clippy --release -p mark-recovery-usb 2>&1 | tee /tmp/clippy_output.txt | grep -E "^error"