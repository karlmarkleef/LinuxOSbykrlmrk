#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/android
source "$HOME/.cargo/env"
for crate in mark-apk-inspector mai-core mai-package-manager mai-waydroid-adapter mai-window-bridge mai-input-bridge mai-audio-bridge mai-graphics-bridge mai-clipboard-bridge mai-notification-bridge mai-security-manager; do
    echo "=== $crate ==="
    cargo test --lib -p $crate 2>&1 | grep -E "^(test result:|running )"
done
