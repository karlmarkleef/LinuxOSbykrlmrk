import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path
import re

# Check installer GUI
gui_path = Path("/mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/gui.py")
if gui_path.exists():
    content = gui_path.read_text()
    print(f"gui.py: {len(content)} chars")
    print("First 2000 chars:")
    print(content[:2000])