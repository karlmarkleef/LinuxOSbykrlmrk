#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== soong ==="
cat .repo/manifests/default.xml | grep -E 'soong' | head -10
echo "=== make ==="
cat .repo/manifests/default.xml | grep -E 'build/make' | head -10