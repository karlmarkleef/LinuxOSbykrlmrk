#!/bin/bash
cd /mnt/h/LinuxOSbykrlmrk/aosp-minimal
cat .repo/manifests/default.xml | grep -E 'path="external/(openssl|boringssl|ssl)"' | head -20