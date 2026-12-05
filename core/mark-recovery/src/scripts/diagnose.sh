#!/bin/bash
# /usr/lib/mark/recovery/diagnose.sh
# Collect comprehensive diagnostics

set -euo pipefail

OUTPUT_DIR="/var/lib/mark/recovery/exports"
TIMESTAMP=$(date +%Y%m%d-%H%M%S)
OUTPUT_FILE="${OUTPUT_DIR}/diagnostics-${TIMESTAMP}.json"

mkdir -p "${OUTPUT_DIR}"

collect() {
    local cmd="$1"
    local name="$2"
    echo "Collecting ${name}..."
    eval "${cmd}" > "${OUTPUT_DIR}/${name}.txt" 2>&1 || true
}

# System info
collect "uname -a" "uname"
collect "cat /etc/os-release" "os-release"
collect "lscpu" "lscpu"
collect "free -h" "memory"
collect "df -h" "disk-usage"

# LVM info
collect "vgs -v" "vgs"
collect "lvs -a -o +devices" "lvs"
collect "pvs -v" "pvs"
collect "dmsetup ls --tree" "dmsetup"

# Thin pool
collect "lvs -o pool_lv,vg_name,data_percent,metadata_percent,health" "thin-pool"

# Snapshots
mark-recovery snapshot list --json > "${OUTPUT_DIR}/snapshots.json" 2>/dev/null || true

# Rollback operations
mark-recovery rollback list --json > "${OUTPUT_DIR}/rollback-ops.json" 2>/dev/null || true

# Thin pool monitor
mark-recovery pool status --json > "${OUTPUT_DIR}/pool-status.json" 2>/dev/null || true

# VG status
mark-recovery vg status --json > "${OUTPUT_DIR}/vg-status.json" 2>/dev/null || true

# Logs
cp -r /var/log/mark "${OUTPUT_DIR}/logs" 2>/dev/null || true

# Journal
mark-recovery journal --json > "${OUTPUT_DIR}/journal.json" 2>/dev/null || true

# Create final JSON bundle
jq -s '.' "${OUTPUT_DIR}"/*.json > "${OUTPUT_FILE}" 2>/dev/null || true

echo "Diagnostics saved to ${OUTPUT_FILE}"