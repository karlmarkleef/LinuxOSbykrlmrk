#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk
cargo build --release -p mark-recovery-usb 2>&1 | tee /tmp/build_output.txt | tail -30