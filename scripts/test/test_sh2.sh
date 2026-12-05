#!/bin/bash
/tmp/m414331-verify/root/lib64/ld-linux-x86-64.so.2 --library-path /tmp/m414331-verify/root/lib64:/tmp/m414331-verify/root/lib /tmp/m414331-verify/root/bin/sh -c "echo M414332_INITRAMFS_OK" > /tmp/final_sh_test2.txt 2>&1
echo "exit_code=$?"
cat /tmp/final_sh_test2.txt 2>/dev/null || echo "NO_OUTPUT_FILE"