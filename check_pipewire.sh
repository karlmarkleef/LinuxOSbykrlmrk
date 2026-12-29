#!/bin/bash
cargo info pipewire@0.10 2>&1 | grep -E "(version|rust-version)"