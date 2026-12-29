#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
echo "=== graphics ==="
cat .repo/manifests/default.xml | grep -E 'path=".*(graphics|gbm|drm|mesa|vulkan).*"' | head -20
echo "=== sync ==="
cat .repo/manifests/default.xml | grep -E 'path=".*sync.*"' | head -10
echo "=== libutils/libcutils/liblog in system/core ==="
cat .repo/manifests/default.xml | grep -E 'path="system/core"' 
echo "=== system/logging ==="
cat .repo/manifests/default.xml | grep -E 'path="system/logging"'