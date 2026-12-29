#!/bin/bash
cargo info zvariant 2>&1 | grep -E "(version|rust-version)"