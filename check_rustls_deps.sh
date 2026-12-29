#!/bin/bash
mkdir -p /tmp/rustls_check/src
cd /tmp/rustls_check
cat > Cargo.toml << 'EOF'
[package]
name = "rustls_check"
version = "0.1.0"
edition = "2021"

[dependencies]
rustls = "=0.21.10"
EOF
cat > src/lib.rs << 'EOF'
EOF
cargo tree 2>&1 | head -40