#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== libc++abi ==="
cat .repo/manifests/default.xml | grep -E 'libc\+\+abi|libcxxabi' | head -10
echo "=== libc++ ==="
cat .repo/manifests/default.xml | grep -E 'libc\+\+' | head -10