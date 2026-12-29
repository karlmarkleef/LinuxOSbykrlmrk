#!/bin/bash
cargo info encoding_rs@0.8.32 2>&1 | grep -E "(version|rust-version)"