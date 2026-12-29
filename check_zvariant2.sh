#!/bin/bash
cargo info zvariant@2.10.0 2>&1 | grep -E "(version|rust-version)"