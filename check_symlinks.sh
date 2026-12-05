#!/bin/bash
find /tmp/m41433-forensic/initramfs_root -type l | while read -r f; do
    target=$(readlink "$f")
    if [ -e "$f" ]; then
        echo "OK: $f -> $target"
    else
        echo "BROKEN: $f -> $target"
    fi
done