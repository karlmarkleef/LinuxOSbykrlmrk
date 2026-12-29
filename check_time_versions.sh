#!/bin/bash
for v in 0.3.55 0.3.54 0.3.53 0.3.52 0.3.51 0.3.50 0.3.49 0.3.48 0.3.47 0.3.46 0.3.45 0.3.44 0.3.43 0.3.42 0.3.41 0.3.40; do
    echo "=== time@$v ==="
    cargo info time@$v 2>&1 | grep -E "(version|rust-version)"
done