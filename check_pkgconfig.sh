#!/bin/bash
pkg-config --list-all | grep -E "gbm|wayland|drm|egl|gles|vulkan|gbm"