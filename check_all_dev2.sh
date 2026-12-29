#!/bin/bash
dpkg -l | grep "dev" | grep -E "gbm|wayland|drm|egl|gles|vulkan|mesa"