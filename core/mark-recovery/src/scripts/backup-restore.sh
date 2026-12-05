#!/bin/bash
# /usr/lib/mark/recovery/backup-restore.sh
# Restic backup/restore wrapper

set -euo pipefail

usage() {
    cat <<EOF
Usage: $0 <COMMAND> [OPTIONS]

Commands:
  backup <TYPE>     Create backup (daily|weekly|monthly|manual)
  restore <ID>      Restore from snapshot ID
  list              List available backups
  verify            Verify backup integrity

Options:
  --repo PATH       Backup repository path
  --target PATH     Restore target directory
  --json            Output as JSON
EOF
}

backup_cmd() {
    local type="${1:-daily}"
    local repo="${RESTIC_REPOSITORY:-/mnt/backup}"

    echo "Creating ${type} backup..."

    # Create snapshot for consistency
    local snapshot_id
    snapshot_id=$(mark-recovery snapshot list --json | jq -r '.[0].id' 2>/dev/null || echo "")

    # Run backup with restic
    restic backup \
        --tag "mark-backup-${type}" \
        --tag "snapshot-${snapshot_id}" \
        --exclude-file /etc/mark/backup/excludes.txt \
        / /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai 2>&1 | logger -t mark-backup

    # Verify
    restic check --read-data

    # Apply retention
    restic forget \
        --keep-daily 14 \
        --keep-weekly 8 \
        --keep-monthly 12 \
        --prune

    # Cleanup snapshot if created
    if [[ -n "${snapshot_id}" ]]; then
        mark-recovery snapshot delete "${snapshot_id}" 2>/dev/null || true
    fi
}

restore_cmd() {
    local snapshot_id="$1"
    local target="${2:-/tmp/restore}"

    if [[ -z "${snapshot_id}" ]]; then
        echo "Error: Snapshot ID required"
        exit 1
    fi

    echo "Restoring snapshot ${snapshot_id} to ${target}..."

    restic restore "${snapshot_id}" --target "${target}"

    echo "Restore completed to ${target}"
}

list_cmd() {
    local repo="${RESTIC_REPOSITORY:-/mnt/backup}"
    restic snapshots --repo "${repo}"
}

verify_cmd() {
    local repo="${RESTIC_REPOSITORY:-/mnt/backup}"
    restic check --read-data --repo "${repo}"
}

main() {
    if [[ $# -lt 1 ]]; then
        echo "Usage: $0 <backup|restore|list|verify> [OPTIONS]"
        exit 1
    fi

    local cmd="$1"
    shift

    case "${cmd}" in
        backup)
            backup_cmd "$@"
            ;;
        restore)
            restore_cmd "$@"
            ;;
        list)
            list_cmd "$@"
            ;;
        verify)
            verify_cmd "$@"
            ;;
        *)
            echo "Unknown command: ${cmd}"
            exit 1
            ;;
    esac
}

main "$@"