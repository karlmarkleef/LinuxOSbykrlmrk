#!/bin/bash
objdump -d /tmp/m4143327/initramfs_root/bin/switch_root > /tmp/m4143327/switch_root.dis 2>&1
echo "DISASSEMBLY_SIZE=$(wc -l < /tmp/m4143327/switch_root.dis)"
grep -n "fork\|execv\|execve\|chroot\|chdir\|mount\|umount\|stat\|fstat\|open\b" /tmp/m4143327/switch_root.dis | head -40
