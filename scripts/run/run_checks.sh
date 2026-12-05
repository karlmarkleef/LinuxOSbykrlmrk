#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk
echo "=== cargo check ==="
cargo check --workspace 2>&1 | grep -E "error|Finished"
echo "EXIT=$?"
