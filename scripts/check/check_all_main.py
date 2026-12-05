import sys
from pathlib import Path
import re

apps = [
    "mark-control-center",
    "mark-launcher",
    "mark-mouse",
    "mark-power-menu",
    "mark-store",
    "mark-wallpaper-ui",
    "mark-settings",
]

for app_name in apps:
    src = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}/src/main.rs")
    if src.exists():
        content = src.read_text()
        sizes = len(re.findall(r'\.set_size_request\(\s*\d+\s*,\s*\d+\s*\)', content))
        sizes2 = len(re.findall(r'\.set_default_size\(\s*\d+\s*,\s*\d+\s*\)', content))
        print(f"{app_name}: set_size_request={sizes}, set_default_size={sizes2}")
    else:
        print(f"{app_name}: main.rs NOT FOUND")