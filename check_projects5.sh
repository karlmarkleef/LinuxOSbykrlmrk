#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== rust ==="
cat .repo/manifests/default.xml | grep -E 'path=".*rust.*"' | head -20