#!/bin/bash
mkdir -p /tmp/ring_check/src
cd /tmp/ring_check
cat > Cargo.toml << 'EOF'
[package]
name = "ring_check"
version = "0.1.0"
edition = "2021"

[dependencies]
ring = "=0.17.14"
EOF
cat > src/lib.rs << 'EOF'
EOF
cargo tree 2>&1 | head -40