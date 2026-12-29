#!/bin/bash
cargo info encoding_rs@0.8.1 2>&1 | grep -E "(version|rust-version)"