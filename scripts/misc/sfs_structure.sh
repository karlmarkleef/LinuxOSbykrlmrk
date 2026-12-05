#!/bin/bash
echo "=== M4.14 sfs root directories ==="
ls -la /tmp/m414_sfs/
echo ""
echo "=== M4.14.3 sfs root directories ==="
ls -la /tmp/m4143_sfs/
echo ""
echo "=== M4.14 sfs file count ==="
find /tmp/m414_sfs -type f | wc -l
echo "=== M4.14.3 sfs file count ==="
find /tmp/m4143_sfs -type f | wc -l
echo ""
echo "=== M4.14 sfs top dirs ==="
ls -d /tmp/m414_sfs/*/ 2>/dev/null | head -30
echo ""
echo "=== M4.14.3 sfs top dirs ==="
ls -d /tmp/m4143_sfs/*/ 2>/dev/null | head -30
