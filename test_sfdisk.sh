#!/bin/bash
cd /tmp
dd if=/dev/zero of=test.img bs=1M count=8192 2>/dev/null
echo "label: gpt
unit: sectors
1: size=+100M, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="MARK-EFI"
2: size=+4M, type=21686148-6449-6E6F-744E-656564454649, name="MARK-BIOS-BOOT"
3: size=+4G, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name="MARK-RECOVERY"
4: size=+0, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name="MARK-PERSISTENCE"" | sfdisk test.img 2>&1
echo "---"
sfdisk -J test.img 2>&1 | head -40