import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path

src = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings/src/main.rs")
content = src.read_text()
print(f"File size: {len(content)} chars")
print("First 1000 chars:")
print(content[:1000])
print("---")
print("Last 1000 chars:")
print(content[-1000:])