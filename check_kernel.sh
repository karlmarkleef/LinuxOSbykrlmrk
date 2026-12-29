#!/bin/bash
# Check kernel configuration for Binder support
echo "=== WSL2 Build-Host Kernel ==="
uname -a
echo ""
echo "=== Binder config check ==="
grep -i binder /boot/config-$(uname -r) 2>/dev/null || echo "No binder config found in /boot/config"
echo ""
echo "=== Ashmem config check ==="
grep -i ashmem /boot/config-$(uname -r) 2>/dev/null || echo "No ashmem config found"
echo ""
echo "=== Virtio-vsock config check ==="
grep -i virtio_vsock /boot/config-$(uname -r) 2>/dev/null || echo "No virtio-vsock config found"
echo ""
echo "=== DRM/GPU config check ==="
grep -i drm /boot/config-$(uname -r) 2>/dev/null | head -20
echo ""
echo "=== Available DRM devices ==="
ls -la /dev/dri/ 2>/dev/null || echo "No /dev/dri"
echo ""
echo "=== Wayland display ==="
echo "WAYLAND_DISPLAY=$WAYLAND_DISPLAY"
echo "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"
ls -la $XDG_RUNTIME_DIR/wayland* 2>/dev/null || echo "No Wayland sockets found"