#!/bin/bash
mkdir -p /tmp/reqwest_check4/src
cd /tmp/reqwest_check4
cat > Cargo.toml << 'EOF'
[package]
name = "reqwest_check4"
version = "0.1.0"
edition = "2021"

[dependencies]
reqwest = { version = "=0.12.0", default-features = false, features = ["json", "rustls-tls", "stream", "gzip"] }
EOF
cat > src/lib.rs << 'EOF'
EOF
cargo tree 2>&1 | head -60