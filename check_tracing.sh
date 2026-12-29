#!/bin/bash
cargo info tracing-subscriber 2>&1 | grep -E "(version|rust-version)"