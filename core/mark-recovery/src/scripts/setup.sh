#!/bin/bash
# /usr/lib/mark/recovery/setup.sh
# Recovery environment setup script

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