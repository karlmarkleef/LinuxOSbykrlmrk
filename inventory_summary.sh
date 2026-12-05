#!/bin/bash
cd /tmp/m414_iso/extract
find . -type f -printf "%s\t%p\n" | sort -k2 > /tmp/m414_files.txt
cd /tmp/m4143_iso/extract
find . -type f -printf "%s\t%p\n" | sort -k2 > /tmp/m4143_files.txt

M414_COUNT=$(wc -l < /tmp/m414_files.txt)
M414_TOTAL=$(awk '{s+=$1} END {print s}' /tmp/m414_files.txt)
M4143_COUNT=$(wc -l < /tmp/m4143_files.txt)
M4143_TOTAL=$(awk '{s+=$1} END {print s}' /tmp/m4143_files.txt)

cat > /tmp/inventory_summary.txt << EOF
=== M4.14 SUMMARY ===
File count: $M414_COUNT
Total extracted size: $M414_TOTAL bytes

=== M4.14.3 SUMMARY ===
File count: $M4143_COUNT
Total extracted size: $M4143_TOTAL bytes

=== M4.14 TOP 15 LARGEST FILES ===
$(sort -rn /tmp/m414_files.txt | head -15)

=== M4.14.3 TOP 15 LARGEST FILES ===
$(sort -rn /tmp/m4143_files.txt | head -15)

=== KEY FILES COMPARISON ===
M4.14 airootfs.sfs:
$(grep "airootfs.sfs" /tmp/m414_files.txt)
M4.14.3 airootfs.sfs:
$(grep "airootfs.sfs" /tmp/m4143_files.txt)

M4.14 vmlinuz-linux:
$(grep "vmlinuz-linux" /tmp/m414_files.txt)
M4.14.3 vmlinuz-linux:
$(grep "vmlinuz-linux" /tmp/m4143_files.txt)

M4.14 initramfs-linux.img:
$(grep "initramfs-linux.img" /tmp/m414_files.txt)
M4.14.3 initramfs-linux.img:
$(grep "initramfs-linux.img" /tmp/m4143_files.txt)

M4.14 efi.img:
$(grep "efi.img" /tmp/m414_files.txt)
M4.14.3 efi.img:
$(grep "efi.img" /tmp/m4143_files.txt)

M4.14 mach_kernel:
$(grep "mach_kernel" /tmp/m414_files.txt)
M4.14.3 mach_kernel:
$(grep "mach_kernel" /tmp/m4143_files.txt)
EOF

echo "DONE"
