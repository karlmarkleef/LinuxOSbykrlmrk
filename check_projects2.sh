#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== libutils ==="
cat .repo/manifests/default.xml | grep -E 'path="system/libutils"' | head -5
echo "=== libcutils ==="
cat .repo/manifests/default.xml | grep -E 'path="system/libcutils"' | head -5
echo "=== liblog ==="
cat .repo/manifests/default.xml | grep -E 'path="system/liblog"' | head -5
echo "=== libsync ==="
cat .repo/manifests/default.xml | grep -E 'path="external/libsync"' | head -5
echo "=== tinyalsa ==="
cat .repo/manifests/default.xml | grep -E 'path="external/tinyalsa"' | head -5
echo "=== libdrm ==="
cat .repo/manifests/default.xml | grep -E 'path="external/libdrm"' | head -5
echo "=== mesa ==="
cat .repo/manifests/default.xml | grep -E 'path="external/mesa"' | head -5