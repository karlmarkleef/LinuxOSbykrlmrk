#!/bin/bash
for v in 1.27.0 1.26.0 1.25.0 1.24.0 1.23.0 1.22.0 1.21.0; do
    echo "=== uuid@$v ==="
    cargo info uuid@$v 2>&1 | grep -E "(version|rust-version)"
done