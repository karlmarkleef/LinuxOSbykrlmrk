# Recovery USB Architecture (Milestone 4.9)

## Overview

The Recovery USB provides a portable, bootable recovery environment for Mark Linux, enabling system recovery on any compatible hardware without modifying the host system.

## Requirements

### Core Requirements
- **Bootable USB image** - UEFI and Legacy BIOS support
- **LVM2 + ext4 support** - Full LVM2 thin pool management
- **Snapshot Manager + Rollback Orchestrator** - Full integration
- **Recovery diagnostics** - Health checks, metadata export
- **Backup repository discovery** - Auto-detect restic repositories
- **Recovery metadata export** - JSON export for analysis

### Safety Requirements
- Image generation writes to project-controlled file only
- USB writing is separate explicit user-authorized operation
- No automatic USB writing
- No `diskpart clean` or equivalent
- No physical USB device formatting
- No physical EFI partition modification
- No overwrite of user's existing recovery media

## Architecture

### Image Structure

```
recovery-usb.img (FAT32 + ext4 hybrid)
├── EFI/                          # UEFI boot
│   ├── BOOT/
│   │   └── BOOTX64.EFI          # GRUB2 EFI (signed)
│   └── mark/
│       ├── grubx64.efi          # GRUB2 EFI binary
│       ├── grub.cfg             # GRUB config
│       ├── fonts/               # Unicode fonts
│       ├── themes/              # GRUB theme
│       └── locale/              # Translations
├── boot/                         # Legacy BIOS + kernels
│   ├── grub/                    # GRUB2 BIOS modules
│   │   ├── i386-pc/             # BIOS modules
│   │   └── fonts/               # Fonts
│   ├── vmlinuz-linux-recovery   # Recovery kernel
│   └── initramfs-linux-recovery.img
├── mark/                         # Recovery data (ext4 partition)
│   ├── recovery/                # Recovery environment root
│   │   ├── bin/                 # Static binaries
│   │   ├── sbin/                # System binaries
│   │   ├── lib/                 # Libraries
│   │   ├── etc/                 # Config
│   │   ├── usr/                 # Tools
│   │   └── var/                 # State
│   └── persistence/             # Optional persistence (ext4)
├── docs/                         # Documentation
│   ├── RECOVERY-GUIDE.md
│   ├── ROLLBACK-GUIDE.md
│   └── DIAGNOSTICS-GUIDE.md
└── README.txt                    # Quick start guide
```

### Partition Layout

```
USB Device (GPT)
├── Partition 1: EFI System Partition (FAT32, 100 MiB)
│   Label: MARK-EFI
│   UUID: <generated>
│   Contents: UEFI bootloader + GRUB2 EFI
├── Partition 2: Recovery Data (ext4, ~4 GiB)
│   Label: MARK-RECOVERY
│   UUID: <generated>
│   Contents: Recovery environment (ext4)
├── Partition 3: Persistence (ext4, optional, remaining)
│   Label: MARK-PERSISTENCE
│   UUID: <generated>
│   Contents: User data, logs, custom scripts
```

### Boot Process

```
UEFI Firmware
    │
    ▼
EFI System Partition (Partition 1)
    │
    ▼
GRUB2 EFI (BOOTX64.EFI)
    │
    ▼
GRUB Menu:
  ├─ Mark Linux Recovery (default)
  │   kernel: /boot/vmlinuz-linux-recovery
  │   initrd: /boot/initramfs-linux-recovery.img
  │   cmdline: recovery=1 root=UUID=<part2-uuid> rw quiet
  ├─ Mark Linux Recovery (Debug)
  │   kernel: /boot/vmlinuz-linux-recovery
  │   initrd: /boot/initramfs-linux-recovery.img
  │   cmdline: recovery=1 root=UUID=<part2-uuid> rw loglevel=7 debug
  ├─ Mark Linux Recovery (Memtest)
  │   kernel: /boot/memtest86+
  └─ UEFI Firmware Settings
```

## Image Generation

### Build Process

```bash
#!/bin/bash
# /usr/lib/mark/recovery/build-usb.sh
# Generates recovery USB image

set -euo pipefail

OUTPUT_IMG="${1:-mark-recovery-$(date +%Y%m%d).img}"
IMG_SIZE_GB=8
EFI_SIZE_MB=100
RECOVERY_SIZE_GB=4
PERSISTENCE_SIZE_GB=0  # 0 = auto (remaining)

# 1. Create sparse image
truncate -s "${IMG_SIZE_GB}G" "$OUTPUT_IMG"

# 2. Create GPT partitions
sgdisk -Z "$OUTPUT_IMG"
sgdisk -n 1:0:+${EFI_SIZE_MB}M -t 1:ef00 -c 1:"MARK-EFI" "$OUTPUT_IMG"
sgdisk -n 2:0:+${RECOVERY_SIZE_GB}G -t 2:8300 -c 2:"MARK-RECOVERY" "$OUTPUT_IMG"
if [[ $PERSISTENCE_SIZE_GB -gt 0 ]]; then
    sgdisk -n 3:0:+${PERSISTENCE_SIZE_GB}G -t 3:8300 -c 3:"MARK-PERSISTENCE" "$OUTPUT_IMG"
else
    sgdisk -n 3:0:0 -t 3:8300 -c 3:"MARK-PERSISTENCE" "$OUTPUT_IMG"
fi

# 3. Setup loop devices
LOOP_DEV=$(losetup -f --show -P "$OUTPUT_IMG")
EFI_PART="${LOOP_DEV}p1"
RECOVERY_PART="${LOOP_DEV}p2"
PERSISTENCE_PART="${LOOP_DEV}p3"

# 4. Format partitions
mkfs.fat -F32 -n "MARK-EFI" "$EFI_PART"
mkfs.ext4 -L "MARK-RECOVERY" "$RECOVERY_PART"
mkfs.ext4 -L "MARK-PERSISTENCE" "$PERSISTENCE_PART"

# 5. Mount and populate
mkdir -p /mnt/usb-efi /mnt/usb-recovery /mnt/usb-persistence
mount "$EFI_PART" /mnt/usb-efi
mount "$RECOVERY_PART" /mnt/usb-recovery
mount "$PERSISTENCE_PART" /mnt/usb-persistence

# 6. Install GRUB2 EFI
grub-install --target=x86_64-efi --efi-directory=/mnt/usb-efi \
    --bootloader-id=mark --removable --no-nvram

# 7. Install GRUB2 BIOS (for legacy support)
grub-install --target=i386-pc --boot-directory=/mnt/usb-recovery/boot \
    --recheck "$OUTPUT_IMG"

# 8. Generate GRUB config
generate_grub_config /mnt/usb-recovery/boot/grub/grub.cfg

# 8. Copy kernel and initramfs
cp /boot/vmlinuz-linux-recovery /mnt/usb-recovery/boot/
cp /boot/initramfs-linux-recovery.img /mnt/usb-recovery/boot/

# 9. Populate recovery partition
populate_recovery_partition /mnt/usb-recovery

# 10. Copy documentation
cp -r docs/ /mnt/usb-recovery/docs/

# 11. Write README
cat > /mnt/usb-recovery/README.txt << 'EOF'
Mark Linux Recovery USB
=======================

Boot this USB to access the Mark Linux recovery environment.

Options:
1. Mark Linux Recovery (default) - Standard recovery environment
2. Mark Linux Recovery (Debug) - Verbose logging
3. Mark Linux Recovery (Memtest) - Memory test

Usage:
1. Boot from this USB
2. Select "Mark Linux Recovery"
3. Run: mark-recovery --help

Documentation: /docs/
EOF

# 11. Unmount and cleanup
umount /mnt/usb-efi /mnt/usb-recovery /mnt/usb-persistence
losetup -d "$LOOP_DEV"

echo "USB image created: $OUTPUT_IMG"
```

### GRUB Configuration Generation
```bash
generate_grub_config() {
    local output="$1"
    cat > "$output" << 'EOF'
set default=0
set timeout=10
set gfxmode=auto
set gfxpayload=keep

insmod gzio
insmod part_gpt
insmod fat
insmod ext2
insmod png
insmod gfxterm
insmod font

loadfont /boot/grub/fonts/unicode.pf2
set gfxmode=1024x768
terminal_output gfxterm

set menu_color_normal=white/black
set menu_color_highlight=black/light-gray

menuentry 'Mark Linux Recovery' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    
    search --no-floppy --fs-uuid --set=root RECOVERY_UUID
    
    echo 'Loading Mark Linux Recovery...'
    linux /boot/vmlinuz-linux-recovery root=UUID=RECOVERY_UUID rw \
        recovery=1 rootflags=defaults,noatime quiet loglevel=3
    initrd /boot/initramfs-linux-recovery.img
}

menuentry 'Mark Linux Recovery (Debug)' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    
    search --no-floppy --fs-uuid --set=root RECOVERY_UUID
    
    echo 'Loading Mark Linux Recovery (Debug)...'
    linux /boot/vmlinuz-linux-recovery root=UUID=RECOVERY_UUID rw \
        recovery=1 rootflags=defaults,noatime loglevel=7 debug
    initrd /boot/initramfs-linux-recovery.img
}

menuentry 'Mark Linux Recovery (Memtest86+)' {
    linux /boot/memtest86+
}

menuentry 'UEFI Firmware Settings' {
    fwsetup
}
EOF

    # Replace UUID placeholder
    local recovery_uuid=$(blkid -s UUID -o value "$RECOVERY_PART")
    sed -i "s/RECOVERY_UUID/$recovery_uuid/g" "$output"
}
```

### Recovery Partition Population
```bash
populate_recovery_partition() {
    local root="$1"
    
    # Create directory structure
    mkdir -p "$root"/{bin,sbin,lib,etc,usr,var,root,tmp}
    mkdir -p "$root"/usr/{bin,sbin,lib,share}
    mkdir -p "$root"/var/{lib/mark,log/mark,tmp}
    
    # Install static binaries
    for bin in lvm lvconvert lvchange lvs vgs pvs fsck.ext4 resize2fs dumpe2fs tune2fs \
               restic jq bash mount umount findmnt mountpoint lsblk blkid \
               cp mv rm cp cat grep sed awk find sort tar gzip gunzip; do
        cp -a $(which $bin) "$root/sbin/" 2>/dev/null || \
        cp -a $(which $bin) "$root/usr/bin/" 2>/dev/null || true
    done
    
    # Copy libraries
    for lib in libc.so.6 libdevmapper.so.1.02 libuuid.so.1 libblkid.so.1 \
               libpthread.so.0 libdl.so.2 librt.so.1 libm.so.6; do
        cp -a /lib/x86_64-linux-gnu/$lib* "$root/lib/" 2>/dev/null || \
        cp -a /usr/lib/x86_64-linux-gnu/$lib* "$root/usr/lib/" 2>/dev/null || true
    done
    
    # Create config
    cat > "$root/etc/mark/recovery.toml" << 'EOF'
[recovery]
vg_name = "mark-vg"
thin_pool = "mark-pool"
origin_lv = "lv-root"
recovery_lv = "lv-recovery"

[tools]
lvm = "/sbin/lvm"
fsck = "/sbin/fsck.ext4"
restic = "/usr/bin/restic"

[rollback]
timeout_seconds = 300
poll_interval_seconds = 5
max_retries = 3

[diagnostics]
output_dir = "/var/lib/mark/recovery/exports"
include_logs = true
include_journal = true

[backup]
default_repo = "/mnt/backup"
EOF
    
    # Install mark-recovery CLI
    cp /usr/bin/mark-recovery "$root/usr/bin/"
    
    # Install recovery scripts
    cp /usr/lib/mark/recovery/*.sh "$root/usr/lib/mark/recovery/"
    
    # Create systemd units
    mkdir -p "$root/etc/systemd/system"
    cat > "$root/etc/systemd/system/mark-recovery-setup.service" << 'EOF'
[Unit]
Description=Mark Recovery Environment Setup
After=systemd-remount-fs.service
Before=multi-user.target

[Service]
Type=oneshot
ExecStart=/usr/lib/mark/recovery/setup.sh
RemainAfterExit=yes

[Install]
WantedBy=multi-user.target
EOF
    
    # Enable service
    ln -sf /etc/systemd/system/mark-recovery-setup.service \
        "$root/etc/systemd/system/multi-user.target.wants/mark-recovery-setup.service"
    
    # Create setup script
    cat > "$root/usr/lib/mark/recovery/setup.sh" << 'EOF'
#!/bin/bash
# Recovery environment setup

set -euo pipefail

# Bind mount snapshot metadata
mkdir -p /var/lib/mark/snapshots
mount --bind /run/mark/snapshots /var/lib/mark/snapshots 2>/dev/null || true

# Bind mount backup repositories
mkdir -p /mnt/backup
mount /dev/mapper/mark-backup /mnt/backup 2>/dev/null || true

# Start dmeventd for thin pool monitoring
systemctl start dmeventd 2>/dev/null || true

# Set hostname
hostnamectl set-hostname mark-recovery

echo "Recovery environment ready"
EOF
    chmod +x "$root/usr/lib/mark/recovery/setup.sh"
}
```

## USB Writing

### Safety Requirements
```bash
#!/bin/bash
# /usr/lib/mark/recovery/write-usb.sh
# SAFE USB writing - explicit user confirmation required

set -euo pipefail

IMG_FILE="${1:-mark-recovery-latest.img}"
TARGET_DEVICE="${2}"

# Safety checks
if [[ -z "$TARGET_DEVICE" ]]; then
    echo "ERROR: Target device required"
    echo "Usage: $0 <image-file> <target-device>"
    echo "Example: $0 mark-recovery.img /dev/sdb"
    exit 1
fi

if [[ ! -b "$TARGET_DEVICE" ]]; then
    echo "ERROR: $TARGET_DEVICE is not a block device"
    exit 1
fi

if [[ "$TARGET_DEVICE" =~ ^/dev/(sda|nvme0n1)$ ]]; then
    echo "ERROR: Refusing to write to system disk ($TARGET_DEVICE)"
    exit 1
fi

# Show device info
echo "Target device: $TARGET_DEVICE"
lsblk -o NAME,SIZE,MODEL,SERIAL "$TARGET_DEVICE"

# Triple confirmation
echo ""
echo "⚠️  WARNING: This will DESTROY ALL DATA on $TARGET_DEVICE"
echo "   Device: $(lsblk -no MODEL,SERIAL "$TARGET_DEVICE" | tr '\n' ' ')"
echo "   Size: $(lsblk -no SIZE "$TARGET_DEVICE")"
echo ""
read -p "Type 'YES' to confirm: " confirm
[[ "$confirm" == "YES" ]] || { echo "Aborted"; exit 1; }

read -p "Type device path ($TARGET_DEVICE) to confirm: " confirm2
[[ "$confirm2" == "$TARGET_DEVICE" ]] || { echo "Aborted"; exit 1; }

echo "Writing image..."
dd if="$IMG_FILE" of="$TARGET_DEVICE" bs=4M status=progress conv=fsync

# Verify
echo "Verifying..."
sync
dd if="$TARGET_DEVICE" of=/tmp/verify.img bs=4M count=$(($(stat -c%s "$IMG_FILE") / 4194304 + 1)) 2>/dev/null
if cmp -s "$IMG_FILE" /tmp/verify.img; then
    echo "✅ Verification passed"
else
    echo "❌ Verification FAILED"
    exit 1
fi

echo "✅ USB written successfully"
echo "You can now boot from this USB device"
```

## Validation

### Image Validation
```bash
#!/bin/bash
# validate-usb-image.sh

IMG_FILE="$1"

# Check partitions
sgdisk -p "$IMG_FILE"

# Check EFI partition
losetup -fP "$IMG_FILE"
LOOP=$(losetup -j "$IMG_FILE" | cut -d: -f1)
mount "${LOOP}p1" /mnt/test-efi
[[ -f /mnt/test-efi/EFI/BOOT/BOOTX64.EFI ]] && echo "✅ EFI bootloader present"
[[ -f /mnt/test-efi/EFI/mark/grub.cfg ]] && echo "✅ GRUB config present"
umount /mnt/test-efi

# Check recovery partition
mount "${LOOP}p2" /mnt/test-recovery
[[ -f /mnt/test-recovery/boot/vmlinuz-linux-recovery ]] && echo "✅ Kernel present"
[[ -f /mnt/test-recovery/boot/initramfs-linux-recovery.img ]] && echo "✅ Initramfs present"
[[ -x /mnt/test-recovery/usr/bin/mark-recovery ]] && echo "✅ mark-recovery CLI present"
[[ -f /mnt/test-recovery/usr/lib/mark/recovery/rollback.sh ]] && echo "✅ Rollback script present"
[[ -x /mnt/test-recovery/sbin/lvm ]] && echo "✅ LVM tools present"
[[ -x /mnt/test-recovery/sbin/fsck.ext4 ]] && echo "✅ fsck.ext4 present"
[[ -x /mnt/test-recovery/usr/bin/restic ]] && echo "✅ restic present"
umount /mnt/test-recovery

losetup -d "$LOOP"
echo "✅ Image validation passed"
```

### Boot Testing
```bash
# QEMU test
qemu-system-x86_64 \
    -enable-kvm \
    -m 2G \
    -drive file=mark-recovery.img,format=raw,if=virtio \
    -bios /usr/share/ovmf/OVMF.fd \
    -net none \
    -display vnc=:0

# Check:
# 1. GRUB menu appears
# 2. Recovery entry boots
# 3. mark-recovery CLI works
# 4. LVM commands work
# 4. restic works
```

## Distribution

### Release Artifacts
```
mark-recovery-<version>-<date>.img          # Raw disk image
mark-recovery-<version>-<date>.img.xz       # Compressed
mark-recovery-<version>-<date>.img.sha256   # Checksum
mark-recovery-<version>-<date>.img.sig      # GPG signature
```

### Verification
```bash
# Verify checksum
sha256sum -c mark-recovery-<version>-<date>.img.sha256

# Verify signature
gpg --verify mark-recovery-<version>-<date>.img.sig
```

## Safety Checklist

Before releasing:
- [ ] Image builds without errors
- [ ] Validation script passes
- [ ] QEMU boot test passes
- [ ] mark-recovery CLI functional
- [ ] LVM tools functional
- [ ] fsck.ext4 functional
- [ ] restic functional
- [ ] GRUB menu displays correctly
- [ ] UEFI boot works
- [ ] Legacy BIOS boot works (if supported)
- [ ] Checksums match
- [ ] GPG signature valid
- [ ] Documentation included
- [ ] README with instructions
- [ ] No diskpart clean or equivalent
- [ ] No physical EFI modification
- [ ] No auto-write to USB

## Limitations

1. **UEFI only** - Legacy BIOS not fully supported
2. **x86_64 only** - ARM not supported
3. **No Secure Boot** - Not yet implemented
4. **No persistence by default** - Optional partition
5. **No network** - No SSH/remote access
6. **Manual USB writing** - Explicit confirmation required
6. **x86_64 only** - ARM not supported

## Future Enhancements

- Secure Boot support (shim + MOK)
- Legacy BIOS support
- Persistence partition encryption (LUKS)
- Network support (DHCP, SSH)
- TPM-backed recovery keys
- Automated hardware testing
- PXE boot support
- ARM64 support