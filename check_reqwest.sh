#!/bin/bash
mkdir -p /tmp/reqwest_check/src
cd /tmp/reqwest_check
cat > Cargo.toml << 'EOF'
[package]
name = "reqwest_check"
version = "0.1.0"
edition = "2021"

[dependencies]
reqwest = { version = "=0.12.0", features = ["json", "rustls-tls", "stream", "gzip"] }
EOF
cat > src/lib.rs << 'EOF'
EOF
cargo tree 2>&1 | head -60