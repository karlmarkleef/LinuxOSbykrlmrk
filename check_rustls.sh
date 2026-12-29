#!/bin/bash
cargo info rustls@0.21.10 2>&1 | grep -E "(version|rust-version)"