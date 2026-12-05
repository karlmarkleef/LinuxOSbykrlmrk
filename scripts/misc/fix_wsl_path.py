#!/usr/bin/env python3
"""Fix /etc/profile PATH issue in WSL."""
import sys

profile_path = '/etc/profile'

with open(profile_path, 'r') as f:
    content = f.read()

# Replace the conditional that prevents PATH from being set inside WSL
old = 'if [ -z "${WSL_DISTRO_NAME}" ]; then'
new = 'if true; then'

if old in content:
    content = content.replace(old, new)
    with open(profile_path, 'w') as f:
        f.write(content)
    print("Fixed /etc/profile: PATH will now be set inside WSL")
else:
    print("Pattern not found - checking file contents...")
    print(content[:500])
