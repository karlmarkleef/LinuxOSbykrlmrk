#!/bin/bash
export PATH="/root/.cargo/bin:$PATH"
losetup -D 2>/dev/null || true
sleep 1
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build_recovery2.sh > /tmp/build_recovery.log 2>&1
echo "RECOVERY_BUILD_EXIT=$?"
