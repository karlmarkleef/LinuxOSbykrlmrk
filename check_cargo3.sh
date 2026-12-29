#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/android
awk '/name = "time-core"/ {found=1} found {print} /^$/ {if (found) exit}' Cargo.lock | head -15