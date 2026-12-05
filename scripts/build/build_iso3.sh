#!/bin/bash
export PATH="/root/.cargo/bin:$PATH"
losetup -D 2>/dev/null || true
sleep 1
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build_iso.sh > /tmp/build_iso2.log 2>&1
echo "ISO_BUILD_EXIT=$?"
