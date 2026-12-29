#!/bin/bash
cargo info sha1 2>&1 | grep -E "(version|rust-version)"