#!/bin/bash
# /usr/lib/mark/backup/get-password.sh
# Restic password retrieval script
# This script should be customized for your environment
#
# Options for password retrieval:
# 1. System keyring (libsecret): secret-tool lookup ...
# 2. Environment variable: echo "$RESTIC_PASSWORD"
# 3. Keyfile: cat /etc/mark/backup/keys/repository.key
# 4. External password manager: pass show ...

set -euo pipefail

# Try keyring first
if command -v secret-tool >/dev/null 2>&1; then
    password=$(secret-tool lookup service mark-backup repository "$(cat /etc/mark/backup.toml | grep '^repository =' | cut -d'=' -f2 | tr -d ' \"')" 2>/dev/null || true)
    if [[ -n "$password" ]]; then
        echo "$password"
        exit 0
    fi
fi

# Try environment variable
if [[ -n "${RESTIC_PASSWORD:-}" ]]; then
    echo "$RESTIC_PASSWORD"
    exit 0
fi

# Try keyfile
keyfile="/etc/mark/backup/keys/$(cat /etc/mark/backup.toml | grep '^repository =' | cut -d'=' -f2 | tr -d ' \"' | sha256sum | cut -d' ' -f1).key"
if [[ -f "$keyfile" ]]; then
    cat "$keyfile"
    exit 0
fi

# Fallback: prompt user (not suitable for automated runs)
if [[ -t 0 ]]; then
    read -rsp "Enter restic password: " password
    echo
    echo "$password"
    exit 0
fi

# No password found
echo "ERROR: No password source available" >&2
exit 1