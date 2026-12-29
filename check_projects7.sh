#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== kati ==="
cat .repo/manifests/default.xml | grep -E 'kati' | head -10
echo "=== blueprint ==="
cat .repo/manifests/default.xml | grep -E 'blueprint' | head -10