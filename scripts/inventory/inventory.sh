#!/bin/bash
echo "=== M4.14 ==="
wc -l /tmp/m414_files.txt
awk '{s+=$1} END {print s}' /tmp/m414_files.txt
echo "=== M4.14.3 ==="
wc -l /tmp/m4143_files.txt
awk '{s+=$1} END {print s}' /tmp/m4143_files.txt
echo ""
echo "=== Top 20 largest files in M4.14 ==="
sort -rn /tmp/m414_files.txt | head -20
echo ""
echo "=== Top 20 largest files in M4.14.3 ==="
sort -rn /tmp/m4143_files.txt | head -20