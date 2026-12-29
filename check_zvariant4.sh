#!/bin/bash
cargo info zvariant@4.0.0 2>&1 | grep -E "(version|rust-version)"