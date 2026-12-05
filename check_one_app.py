import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path
import re

app_name = "mark-settings"
app_path = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}")

if not app_path.exists():
    print(f"{app_name}: NOT FOUND")
    sys.exit(1)

print(f"Checking {app_name}...")

for ext in [".rs", ".ui", ".xml"]:
    for f in Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}").rglob(f"*{ext}"):
        if "target" not in f.parts and ".git" not in f.parts:
            content = f.read_text()
            sizes = re.findall(r'\.set_size_request\(\s*\d+\s*,\s*\d+\s*\)', content)
            sizes2 = re.findall(r'\.set_default_size\(\s*\d+\s*,\s*\d+\s*\)', content)
            widths = re.findall(r'<property name="width_request">\d+</property>', content)
            heights = re.findall(r'<property name="height_request">\d+</property>', content)
            if sizes or sizes2:
                print(f"  {f.name}: set_size_request={len(sizes)}, set_default_size={len(sizes2)}")
            if widths or heights:
                print(f"  {f.name}: width_req={len(widths)}, height_req={len(heights)}")