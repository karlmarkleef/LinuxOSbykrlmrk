#!/bin/bash
cargo info encoding_rs@0.8.28 2>&1 | grep -E "(version|rust-version)"