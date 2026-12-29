#!/bin/bash
echo "=== System Resources ==="
free -h
echo ""
echo "=== CPU ==="
lscpu | head -20
echo ""
echo "=== GPU / DRM ==="
lspci | grep -i vga
echo ""
echo "=== DRM devices detail ==="
for dev in /dev/dri/card*; do
    echo "Device: $dev"
    cat /sys/class/drm/$(basename $dev)/device/uevent 2>/dev/null || echo "  No uevent"
done
echo ""
echo "=== libgbm / libdrm availability ==="
pkg-config --list-all | grep -E "gbm|drm|wayland|egl|gles|vulkan"
echo ""
echo "=== Storage ==="
df -h /mnt/h
echo ""
echo "=== LXC availability ==="
which lxc-create lxc-start lxc-attach lxc-ls 2>/dev/null || echo "LXC not installed"
echo ""
echo "=== Weston / WayVNC availability ==="
which weston wayvnc 2>/dev/null || echo "Not installed"
echo ""
echo "=== AOSP build tools ==="
which repo git curl python3 2>/dev/null
echo "Java: $(which java 2>/dev/null || echo 'not found')"
java -version 2>&1 | head -3