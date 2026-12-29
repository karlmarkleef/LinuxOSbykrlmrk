#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/android
source "$HOME/.cargo/env"
cargo test --lib -p mai-core 2>&1 | grep -E "^(test result:|running )"