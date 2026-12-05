import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from auto_repair_responsive_ui import ResponsiveUIFixer
from pathlib import Path

# Test the fixer directly on a file
src = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings/src/main.rs")
print(f"Reading {src}")
content = src.read_text()
print(f"File size: {len(content)} chars")
print("First 500 chars:")
print(content[:500])
print("---")
print("Last 500 chars:")
print(content[-500:])