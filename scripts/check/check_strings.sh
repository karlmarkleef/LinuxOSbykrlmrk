#!/bin/bash
strings /tmp/m41433-forensic/initramfs_root/bin/sh | grep -E "^/(lib|usr/lib|usr|etc|bin|sbin)/" | head -20