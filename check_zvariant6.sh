#!/bin/bash
cargo info zvariant@5.15.1 2>&1 | grep -E "(version|rust-version)"