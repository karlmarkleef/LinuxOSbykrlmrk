import sys
from pathlib import Path
import re

# Check specific known UI files
ui_files = [
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-control-center/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-launcher/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-mouse/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-power-menu/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-store/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-wallpaper-ui/src/main.ui",
    "/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings/src/main.ui",
]

for ui_path in ui_files:
    p = Path(ui_path)
    if p.exists():
        content = p.read_text()
        widths = re.findall(r'<property name="width_request">\d+</property>', content)
        heights = re.findall(r'<property name="height_request">\d+</property>', content)
        if widths or heights:
            print(f"  {p.name}: width_req={len(widths)}, height_req={len(heights)}")
        else:
            print(f"  {p.name}: OK (no hardcoded sizes)")
    else:
        print(f"  {p.name}: NOT FOUND")