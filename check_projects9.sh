#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== libselinux ==="
cat .repo/manifests/default.xml | grep -E 'libselinux' | head -10
echo "=== libsepol ==="
cat .repo/manifests/default.xml | grep -E 'libsepol' | head -10
echo "=== selinux ==="
cat .repo/manifests/default.xml | grep -E 'selinux' | head -10