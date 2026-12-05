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
    app_path = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}")
    if not app_path.exists():
        print(f"{app_name}: NOT FOUND")
        continue
    
    # Check .ui files
    for ui_file in Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}").rglob("*.ui"):
        content = ui_file.read_text()
        widths = re.findall(r'<property name="width_request">\d+</property>', content)
        heights = re.findall(r'<property name="height_request">\d+</property>', content)
        if widths or heights:
            print(f"  {app_name}/{ui_file.name}: width_req={len(widths)}, height_req={len(heights)}")
    
    # Check .xml files (GTK UI)
    for xml_file in Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}").rglob("*.xml"):
        content = xml_file.read_text()
        widths = re.findall(r'<property name="width_request">\d+</property>', content)
        heights = re.findall(r'<property name="height_request">\d+</property>', content)
        if widths or heights:
            print(f"  {app_name}/{xml_file.name}: width_req={len(widths)}, height_req={len(heights)}")
    
    # Check .glade files
    for glade_file in Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}").rglob("*.glade"):
        content = glade_file.read_text()
        widths = re.findall(r'<property name="width_request">\d+</property>', content)
        heights = re.findall(r'<property name="height_request">\d+</property>', content)
        if widths or heights:
            print(f"  {app_name}/{glade_file.name}: width_req={len(widths)}, height_req={len(heights)}")