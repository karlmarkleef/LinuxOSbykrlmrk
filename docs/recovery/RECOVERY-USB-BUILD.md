# Recovery USB Build Process (Milestone 4.9)

## Overview

This document describes the build process for the Mark Linux Recovery USB image, including dependencies, build steps, and customization options.

## Prerequisites

### Build Host Requirements
- Linux x86_64 (tested on Ubuntu 22.04+, Arch, Fedora 38+)
- Root/sudo access
- 16 GB+ free disk space
- Internet access (for package downloads)

### Required Packages

#### Ubuntu/Debian
```bash
sudo apt-get update
sudo apt-get install -y \
    qemu-system-x86_64 \
    qemu-utils \
    ovmf \
    grub-efi-amd64-signed \
    grub-pc-bin \
    grub-common \
    mtools \
    dosfstools \
    e2fsprogs \
    sgdisk \
    util-linux \
    coreutils \
    findutils \
    grep \
    sed \
    awk \
    jq \
    restic \
    lvm2 \
    cryptsetup \
    squashfs-tools \
    xorriso \
    syslinux \
    syslinux-utils
```

#### Arch Linux
```bash
sudo pacman -S --needed \
    qemu-full \
    ovmf \
    grub \
    mtools \
    dosfstools \
    e2fsprogs \
    sgdisk_util \
    util-linux \
    coreutils \
    findutils \
    grep \
    sed \
    gawk \
    jq \
    restic \
    lvm2 \
    cryptsetup \
    squashfs-tools \
    xorriso \
    syslinux
```

#### Fedora/RHEL
```bash
sudo dnf install -y \
    qemu-kvm \
    qemu-img \
    edk2-ovmf \
    grub2-efi-x64 \
    grub2-pc \
    mtools \
    dosfstools \
    e2fsprogs \
    sgdisk \
    util-linux \
    coreutils \
    findutils \
    grep \
    sed \
    gawk \
    jq \
    restic \
    lvm2 \
    cryptsetup \
    squashfs-tools \
    xorriso \
    syslinux
```

## Build Scripts

### Main Build Script
```bash
#!/bin/bash
# /usr/lib/mark/recovery/build-usb.sh
# Mark Linux Recovery USB Image Builder

set -euo pipefail

# Configuration
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
BUILD_DIR="${BUILD_DIR:-$PROJECT_ROOT/build/recovery-usb}"
OUTPUT_DIR="${OUTPUT_DIR:-$PROJECT_ROOT/dist}"
VERSION="${VERSION:-$(git describe --tags --always --dirty 2>/dev/null || echo "dev")}"
DATE="$(date +%Y%m%d)"
IMG_NAME="mark-recovery-${VERSION}-${DATE}"
IMG_FILE="${BUILD_DIR}/${IMG_NAME}.img"
LOG_FILE="${BUILD_DIR}/build.log"

# Image configuration
IMG_SIZE_GB=8
EFI_SIZE_MB=100
RECOVERY_SIZE_GB=4
PERSISTENCE_SIZE_GB=0  # 0 = auto (remaining space)

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

log() {
    echo -e "${BLUE}[$(date '+%H:%M:%S')]${NC} $*" | tee -a "$LOG_FILE"
}

log_success() {
    echo -e "${GREEN}[$(date '+%H:%M:%S')] ✅ $*${NC}" | tee -a "$LOG_FILE"
}

log_warn() {
    echo -e "${YELLOW}[$(date '+%H:%M:%S')] ⚠️  $*${NC}" | tee -a "$LOG_FILE"
}

log_error() {
    echo -e "${RED}[$(date '+%H:%M:%S')] ❌ $*${NC}" | tee -a "$LOG_FILE"
}

cleanup() {
    log "Cleaning up..."
    # Unmount any mounted partitions
    for mount in /mnt/usb-*; do
        if mountpoint -q "$mount" 2>/dev/null; then
            umount "$mount" 2>/dev/null || true
        fi
    done
    # Detach loop devices
    if [[ -n "${LOOP_DEV:-}" ]]; then
        losetup -d "$LOOP_DEV" 2>/dev/null || true
    fi
}

trap cleanup EXIT

main() {
    log "Starting Mark Linux Recovery USB build"
    log "Version: $VERSION"
    log "Build directory: $BUILD_DIR"
    log "Output: $IMG_FILE"
    
    # Setup
    mkdir -p "$BUILD_DIR" "$OUTPUT_DIR"
    > "$LOG_FILE"
    
    check_prerequisites
    create_image
    create_partitions
    format_partitions
    install_grub
    populate_partitions
    generate_checksums
    create_archives
    
    log_success "Build completed successfully!"
    log "Image: $IMG_FILE"
    log "Checksums: ${IMG_FILE}.sha256"
    if [[ -f "${IMG_FILE}.sig" ]]; then
        log "Signature: ${IMG_FILE}.sig"
    fi
}

check_prerequisites() {
    log "Checking prerequisites..."
    
    local required=("sgdisk" "mkfs.fat" "mkfs.ext4" "losetup" "grub-install" "grub-mkconfig" "cpio" "xz" "sha256sum")
    for cmd in "${required[@]}"; do
        if ! command -v "$cmd" &>/dev/null; then
            log_error "Required command not found: $cmd"
            exit 1
        fi
    done
    
    # Check for kernel and initramfs
    if [[ ! -f "/boot/vmlinuz-linux-recovery" ]]; then
        log_warn "Recovery kernel not found at /boot/vmlinuz-linux-recovery"
        log_warn "Using main kernel as fallback"
        if [[ ! -f "/boot/vmlinuz-linux" ]]; then
            log_error "No kernel found at /boot/vmlinuz-linux"
            exit 1
        fi
    fi
    
    if [[ ! -f "/boot/initramfs-linux-recovery.img" ]]; then
        log_warn "Recovery initramfs not found at /boot/initramfs-linux-recovery.img"
        log_warn "Using main initramfs as fallback"
        if [[ ! -f "/boot/initramfs-linux.img" ]]; then
            log_error "No initramfs found at /boot/initramfs-linux.img"
            exit 1
        fi
    fi
    
    # Check for mark-recovery binary
    if [[ ! -x "/usr/bin/mark-recovery" ]]; then
        log_warn "mark-recovery binary not found at /usr/bin/mark-recovery"
        log_warn "Build may fail if binary not available"
    fi
    
    log_success "Prerequisites check passed"
}

create_image() {
    log "Creating sparse image file..."
    truncate -s "${IMG_SIZE_GB}G" "$IMG_FILE"
    log_success "Image file created: $IMG_FILE (${IMG_SIZE_GB}GB)"
}

create_partitions() {
    log "Creating GPT partitions..."
    
    # Zap existing partition table
    sgdisk -Z "$IMG_FILE"
    
    # Partition 1: EFI System Partition
    sgdisk -n 1:0:+${EFI_SIZE_MB}M \
           -t 1:ef00 \
           -c 1:"MARK-EFI" \
           "$IMG_FILE"
    
    # Partition 2: Recovery Data
    sgdisk -n 2:0:+${RECOVERY_SIZE_GB}G \
           -t 2:8300 \
           -c 2:"MARK-RECOVERY" \
           "$IMG_FILE"
    
    # Partition 3: Persistence (optional)
    if [[ $PERSISTENCE_SIZE_GB -gt 0 ]]; then
        sgdisk -n 3:0:+${PERSISTENCE_SIZE_GB}G \
               -t 3:8300 \
               -c 3:"MARK-PERSISTENCE" \
               "$IMG_FILE"
    else
        sgdisk -n 3:0:0 \
               -t 3:8300 \
               -c 3:"MARK-PERSISTENCE" \
               "$IMG_FILE"
    fi
    
    # Verify
    sgdisk -p "$IMG_FILE"
    log_success "Partitions created"
}

format_partitions() {
    log "Setting up loop device and formatting partitions..."
    
    LOOP_DEV=$(losetup -f --show -P "$IMG_FILE")
    log "Loop device: $LOOP_DEV"
    
    EFI_PART="${LOOP_DEV}p1"
    RECOVERY_PART="${LOOP_DEV}p2"
    PERSISTENCE_PART="${LOOP_DEV}p3"
    
    # Wait for partitions to appear
    sleep 1
    
    # Format EFI partition (FAT32)
    log "Formatting EFI partition (FAT32)..."
    mkfs.fat -F32 -n "MARK-EFI" "$EFI_PART"
    
    # Format Recovery partition (ext4)
    log "Formatting Recovery partition (ext4)..."
    mkfs.ext4 -L "MARK-RECOVERY" -F "$RECOVERY_PART"
    
    # Format Persistence partition (ext4)
    log "Formatting Persistence partition (ext4)..."
    mkfs.ext4 -L "MARK-PERSISTENCE" -F "$PERSISTENCE_PART"
    
    log_success "Partitions formatted"
}

install_grub() {
    log "Installing GRUB2..."
    
    # Mount partitions
    mkdir -p /mnt/usb-efi /mnt/usb-recovery /mnt/usb-persistence
    mount "$EFI_PART" /mnt/usb-efi
    mount "$RECOVERY_PART" /mnt/usb-recovery
    mount "$PERSISTENCE_PART" /mnt/usb-persistence
    
    # Install GRUB2 EFI
    log "Installing GRUB2 EFI..."
    grub-install --target=x86_64-efi \
        --efi-directory=/mnt/usb-efi \
        --bootloader-id=mark \
        --removable \
        --no-nvram \
        --modules="part_gpt part_msdos fat ext2 normal configfile linux loopback search search_fs_uuid search_label search_fs_file gzio gfxterm font png" \
        2>&1 | tee -a "$LOG_FILE"
    
    # Install GRUB2 BIOS (for legacy support)
    log "Installing GRUB2 BIOS..."
    grub-install --target=i386-pc \
        --boot-directory=/mnt/usb-recovery/boot \
        --recheck \
        --modules="part_gpt part_msdos fat ext2 normal configfile linux loopback search search_fs_uuid search_label search_fs_file gzio gfxterm font png" \
        "$IMG_FILE" \
        2>&1 | tee -a "$LOG_FILE"
    
    # Generate GRUB config
    log "Generating GRUB configuration..."
    generate_grub_config /mnt/usb-recovery/boot/grub/grub.cfg
    
    log_success "GRUB2 installed"
}

populate_partitions() {
    log "Populating partitions..."
    
    # Copy kernel and initramfs
    log "Copying kernel and initramfs..."
    local kernel_src="/boot/vmlinuz-linux-recovery"
    local initramfs_src="/boot/initramfs-linux-recovery.img"
    
    if [[ ! -f "$kernel_src" ]]; then
        kernel_src="/boot/vmlinuz-linux"
    fi
    if [[ ! -f "$initramfs_src" ]]; then
        initramfs_src="/boot/initramfs-linux.img"
    fi
    
    cp "$kernel_src" /mnt/usb-recovery/boot/vmlinuz-linux-recovery
    cp "$initramfs_src" /mnt/usb-recovery/boot/initramfs-linux-recovery.img
    
    # Populate recovery partition
    log "Populating recovery partition..."
    populate_recovery_partition /mnt/usb-recovery
    
    # Copy documentation
    log "Copying documentation..."
    local doc_src="${PROJECT_ROOT}/docs"
    if [[ -d "$doc_src" ]]; then
        cp -r "$doc_src" /mnt/usb-recovery/docs/
    fi
    
    # Write README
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
    
    # Unmount
    umount /mnt/usb-efi /mnt/usb-recovery /mnt/usb-persistence
    losetup -d "$LOOP_DEV"
    LOOP_DEV=""
    
    log_success "Partitions populated"
}

generate_grub_config() {
    local output="$1"
    local recovery_uuid=$(blkid -s UUID -o value "$RECOVERY_PART")
    
    cat > "$output" << EOF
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
    
    search --no-floppy --fs-uuid --set=root $recovery_uuid
    
    echo 'Loading Mark Linux Recovery...'
    linux /boot/vmlinuz-linux-recovery root=UUID=$recovery_uuid rw \
        recovery=1 rootflags=defaults,noatime quiet loglevel=3
    initrd /boot/initramfs-linux-recovery.img
}

menuentry 'Mark Linux Recovery (Debug)' --class mark --class gnu-linux --class gnu --class os {
    load_video
    set gfxpayload=keep
    insmod gzio
    insmod part_gpt
    insmod ext2
    
    search --no-floppy --fs-uuid --set=root $recovery_uuid
    
    echo 'Loading Mark Linux Recovery (Debug)...'
    linux /boot/vmlinuz-linux-recovery root=UUID=$recovery_uuid rw \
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
}

populate_recovery_partition() {
    local root="$1"
    
    log "Creating directory structure..."
    mkdir -p "$root"/{bin,sbin,lib,lib64,etc,usr,var,root,tmp,sys,proc,dev,run}
    mkdir -p "$root"/usr/{bin,sbin,lib,lib64,share,libexec}
    mkdir -p "$root"/var/{lib/mark,log/mark,tmp,cache,lock}
    mkdir -p "$root"/etc/{systemd/system,mark}
    mkdir -p "$root"/usr/lib/mark/recovery
    
    # Install static binaries
    log "Installing static binaries..."
    local binaries=(
        "lvm" "lvconvert" "lvchange" "lvs" "vgs" "pvs" "pvscan" "vgscan" "lvscan"
        "fsck.ext4" "resize2fs" "dumpe2fs" "tune2fs" "e2fsck"
        "restic" "jq"
        "bash" "sh" "dash"
        "mount" "umount" "findmnt" "mountpoint" "lsblk" "blkid" "blockdev"
        "cp" "mv" "rm" "cp" "cat" "grep" "sed" "awk" "find" "sort" "tar" "gzip" "gunzip" "xz" "unxz"
        "mkdir" "rmdir" "ln" "chmod" "chown" "chgrp" "sync" "sleep" "date" "hostname"
        "ip" "ss" "ping" "nslookup" "dig" "curl" "wget"
        "systemctl" "systemd-analyze" "journalctl" "loginctl"
        "cryptsetup" "cryptsetup-ssh"
    )
    
    for bin in "${binaries[@]}"; do
        local src=$(which "$bin" 2>/dev/null || true)
        if [[ -n "$src" && -x "$src" ]]; then
            if [[ "$src" == */sbin/* ]]; then
                cp -a "$src" "$root/sbin/" 2>/dev/null || true
            else
                cp -a "$src" "$root/usr/bin/" 2>/dev/null || true
            fi
        fi
    done
    
    # Copy libraries
    log "Copying libraries..."
    local libs=(
        "libc.so.6" "libdevmapper.so.1.02" "libuuid.so.1" "libblkid.so.1"
        "libpthread.so.0" "libdl.so.2" "librt.so.1" "libm.so.6"
        "libcrypt.so.1" "libselinux.so.1" "libpcre2-8.so.0" "liblzma.so.5"
        "libz.so.1" "liblz4.so.1" "libzstd.so.1" "libgcc_s.so.1"
        "libstdc++.so.6" "libbz2.so.1" "libcap.so.2" "libattr.so.1"
        "libacl.so.1" "libudev.so.1" "libkmod.so.2" "libmount.so.1"
        "libsmartcols.so.1" "libfdisk.so.1" "libparted.so.2" "libuuid.so.1"
        "libtinfo.so.6" "libreadline.so.8" "libhistory.so.8" "libncursesw.so.6"
    )
    
    for lib in "${libs[@]}"; do
        for path in /lib/x86_64-linux-gnu /usr/lib/x86_64-linux-gnu /lib /usr/lib; do
            if [[ -f "$path/$lib" ]]; then
                cp -a "$path/$lib"* "$root/lib/" 2>/dev/null || true
                cp -a "$path/$lib"* "$root/lib64/" 2>/dev/null || true
                cp -a "$path/$lib"* "$root/usr/lib/" 2>/dev/null || true
                break
            fi
        done
    done
    
    # Copy ld-linux
    cp -a /lib64/ld-linux-x86-64.so.2 "$root/lib64/" 2>/dev/null || true
    cp -a /lib/ld-linux-x86-64.so.2 "$root/lib/" 2>/dev/null || true
    
    # Create config
    log "Creating configuration..."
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
    if [[ -x "/usr/bin/mark-recovery" ]]; then
        cp /usr/bin/mark-recovery "$root/usr/bin/"
    fi
    
    # Install recovery scripts
    local script_dir="${PROJECT_ROOT}/core/mark-recovery-orchestrator/src"
    if [[ -d "$script_dir" ]]; then
        for script in rollback.sh diagnose.sh backup-restore.sh export-metadata.sh; do
            if [[ -f "${script_dir}/${script}" ]]; then
                cp "${script_dir}/${script}" "$root/usr/lib/mark/recovery/"
            fi
        done
    fi
    
    # Create systemd units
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
    
    mkdir -p "$root/etc/systemd/system/multi-user.target.wants"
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
    
    # Create GRUB fonts directory
    mkdir -p "$root/boot/grub/fonts"
    if [[ -f "/usr/share/grub/unicode.pf2" ]]; then
        cp /usr/share/grub/unicode.pf2 "$root/boot/grub/fonts/"
    fi
    
    # Copy Memtest86+
    if [[ -f "/boot/memtest86+" ]]; then
        cp /boot/memtest86+ "$root/boot/"
    elif [[ -f "/usr/lib/memtest86+/memtest86+.bin" ]]; then
        cp /usr/lib/memtest86+/memtest86+.bin "$root/boot/memtest86+"
    fi
    
    # Create symlinks
    ln -sf /usr/bin/bash "$root/bin/bash"
    ln -sf /usr/bin/bash "$root/bin/sh"
    
    log_success "Recovery partition populated"
}

generate_checksums() {
    log "Generating checksums..."
    
    cd "$(dirname "$IMG_FILE")"
    sha256sum "$(basename "$IMG_FILE")" > "$(basename "$IMG_FILE").sha256"
    
    log_success "Checksums generated: ${IMG_FILE}.sha256"
}

create_archives() {
    log "Creating compressed archive..."
    
    cd "$(dirname "$IMG_FILE")"
    local base=$(basename "$IMG_FILE")
    
    # Compress with xz (best compression)
    xz -T0 -9 -v -k "$base" 2>&1 | tee -a "$LOG_FILE"
    
    # Update checksum for compressed file
    sha256sum "${base}.xz" > "${base}.xz.sha256"
    
    log_success "Compressed archive created: ${IMG_FILE}.xz"
}

# Run main if script executed directly
if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
    main "$@"
fi