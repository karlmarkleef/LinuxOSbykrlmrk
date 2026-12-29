#!/bin/bash
cargo info time 2>&1 | grep -E "(version|rust-version)"