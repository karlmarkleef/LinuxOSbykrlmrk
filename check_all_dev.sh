#!/bin/bash
dpkg -l | grep -E "dev$" | grep -E "gbm|wayland|drm|egl|gles|vulkan|mesa"