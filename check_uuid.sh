#!/bin/bash
cargo info uuid@1.28.0 2>&1 | grep -E "(version|rust-version)"