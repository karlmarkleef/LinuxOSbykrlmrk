#!/bin/bash
/tmp/m41433-forensic/initramfs_root/lib64/ld-linux-x86-64.so.2 --library-path /tmp/m41433-forensic/initramfs_root/lib64:/tmp/m41433-forensic/initramfs_root/lib /tmp/m41433-forensic/initramfs_root/bin/sh -c "echo initramfs_sh_executed_successfully" > /tmp/sh_test_output.txt 2>&1
echo "exit_code=$?"
cat /tmp/sh_test_output.txt 2>/dev/null || echo "NO_OUTPUT_FILE"