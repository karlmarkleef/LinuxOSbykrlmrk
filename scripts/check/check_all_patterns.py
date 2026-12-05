import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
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

for app_name in ["mark-control-center", "mark-launcher", "mark-mouse", "mark-power-menu", "mark-store", "mark-wallpaper-ui"]:
    src_dir = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}/src")
    if not src_dir.exists():
        print(f"{app_name}: src dir NOT FOUND")
        continue
    
    for rs_file in src_dir.glob("*.rs"):
        content = rs_file.read_text()
        patterns = {
            "set_size_request": r'\.set_size_request\(',
            "set_default_size": r'\.set_default_size\(',
            "set_hexpand": r'\.set_hexpand\(',
            "set_vexpand": r'\.set_vexpand\(',
            "set_halign": r'\.set_halign\(',
            "set_valign": r'\.set_valign\(',
            "set_margin": r'\.set_margin',
            "set_hexpand_set": r'\.set_hexpand_set\(',
            "set_vexpand_set": r'\.set_vexpand_set\(',
            "set_hexpand_set": r'\.set_hexpand_set\(',
            "set_vexpand_set": r'\.set_vexpand_set\(',
        }
        
        print(f"\n{app_name}/{rs_file.name}:")
        for name, pattern in patterns.items():
            matches = len(re.findall(pattern, content))
            if matches:
                print(f"  {name}: {matches} occurrences")