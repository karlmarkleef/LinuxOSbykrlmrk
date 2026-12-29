#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/android
source "$HOME/.cargo/env"
cargo test --lib --workspace 2>&1 | grep -E "^(running|test result:)"