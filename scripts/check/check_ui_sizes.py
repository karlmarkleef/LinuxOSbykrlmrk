import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path
import re

apps = [
    "mark-control-center",
    "mark-launcher", 
    "mark-mouse",
    "mark-power-menu",
    "mark-control-center",
    "mark-store",
    "mark-wallpaper-ui",
]

for app_name in apps:
    app_path = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}")
    if not app_path.exists():
        print(f"{app_name}: NOT FOUND")
        continue
    
    # Check Rust files
    for ext in [".rs", ".ui", ".xml"]:
        for f in Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}").rglob(f"*{ext}"):
            if "target" not in f.parts and ".git" not in f.parts:
                content = f.read_text()
                # Check for hardcoded sizes
                sizes = re.findall(r'\.set_size_request\(\s*\d+\s*,\s*\d+\s*\)', content)
                sizes2 = re.findall(r'\.set_default_size\(\s*\d+\s*,\s*\d+\s*\)', content)
                sizes3 = re.findall(r'width_request.*\d+', content)
                sizes4 = re.findall(r'height_request.*\d+', content)
                if sizes or sizes2 or sizes3 or sizes4:
                    print(f"  {app_name}/{f.name}: set_size_request={len(sizes)}, set_default_size={len(sizes2)}, width_req={len(sizes3)}, height_req={len(sizes4)}")
    
    # Check .ui files for hardcoded sizes
    for ui_file in Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}").rglob("*.ui"):
        if "target" not in ui_file.parts:
            content = ui_file.read_text()
            widths = re.findall(r'<property name="width_request">\d+</property>', content)
            heights = re.findall(r'<property name="height_request">\d+</property>', content)
            if widths or heights:
                print(f"  {app_name}/{ui_file.name}: width_req={len(widths)}, height_req={len(heights)}")