#!/bin/bash
# /usr/lib/mark/recovery/rollback.sh
# Wrapper for mark-recovery rollback execute

set -euo pipefail

usage() {
    cat <<EOF
Usage: $0 <SNAPSHOT_ID> <AUTH_TOKEN> <REASON>
Execute rollback to specified snapshot.
EOF
}

main() {
    if [[ $# -ne 3 ]]; then
        usage
        exit 1
    fi

    local snapshot_id="$1"
    local auth_token="$2"
    local reason="$3"

    mark-recovery rollback execute "$snapshot_id" \
        --auth-token "$auth_token" \
        --reason "$reason" \
        --json
}

main "$@"