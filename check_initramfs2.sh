#!/bin/bash
cd /tmp/m4143-final-final/extract
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -i "lib64/ld-linux\|lib64/libc\|lib/ld-linux\|lib/libc"