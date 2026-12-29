#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== cmake ==="
cat .repo/manifests/default.xml | grep -E 'cmake' | head -10
echo "=== python ==="
cat .repo/manifests/default.xml | grep -E 'python' | head -10