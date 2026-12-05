import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path
import re

# Check all .rs files in desktop apps for UI construction patterns
apps = [
    "mark-control-center",
    "mark-launcher",
    "mark-mouse",
    "mark-power-menu",
    "mark-store",
    "mark-wallpaper-ui",
    "mark-settings",
]

for app_name in ["mark-settings"]:
    app_path = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}")
    if not app_path.exists():
        print(f"{app_name}: NOT FOUND")
        continue
    
    print(f"\n=== {app_name} ===")
    
    # Check all .rs files in src/
    src_dir = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}/src")
    if src_dir.exists():
        for rs_file in src_dir.glob("*.rs"):
            if rs_file.name == "main.rs":
                continue
            content = rs_file.read_text()
            
            # Check for various UI construction patterns
            patterns = {
                "set_size_request": r'\.set_size_request\(',
                "set_default_size": r'\.set_default_size\(',
                "set_min_content_width": r'\.set_min_content_width\(',
                "set_min_content_height": r'\.set_min_content_height\(',
                "width_request": r'width_request',
                "height_request": r'height_request',
                "set_min_width": r'\.set_min_width\(',
                "set_min_height": r'\.set_min_height\(',
                "set_hexpand": r'\.set_hexpand\(',
                "set_vexpand": r'\.set_vexpand\(',
                "set_halign": r'\.set_halign\(',
                "set_valign": r'\.set_valign\(',
                "set_margin": r'\.set_margin',
                "set_margin_start": r'\.set_margin_start\(',
                "set_margin_end": r'\.set_margin_end\(',
                "set_margin_top": r'\.set_margin_top\(',
                "set_margin_bottom": r'\.set_margin_bottom\(',
                "set_margin_start": r'\.set_margin_start\(',
                "set_margin_end": r'\.set_margin_end\(',
                "set_margin_top": r'\.set_margin_top\(',
                "set_margin_bottom": r'\.set_margin_bottom\(',
                "set_hexpand_set": r'\.set_hexpand_set\(',
                "set_vexpand_set": r'\.set_vexpand_set\(',
            }
            
            print(f"\n  {rs_file.name}:")
            for name, pattern in patterns.items():
                matches = re.findall(pattern, content)
                if matches:
                    print(f"  {name}: {len(matches)} occurrences")
                    # Show first few matches
                    for i, match in enumerate(matches[:3]):
                        print(f"    {match[:80]}")