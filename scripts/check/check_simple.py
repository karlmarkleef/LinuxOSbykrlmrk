import sys
from pathlib import Path
import re

app_name = "mark-settings"
app_path = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}")

if not app_path.exists():
    print(f"{app_name}: NOT FOUND")
    sys.exit(1)

print(f"Checking {app_name}...")

# Just check the main.rs file
src = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}/src/main.rs")
if src.exists():
    content = src.read_text()
    sizes = re.findall(r'\.set_size_request\(\s*\d+\s*,\s*\d+\s*\)', content)
    sizes2 = re.findall(r'\.set_default_size\(\s*\d+\s*,\s*\d+\s*\)', content)
    print(f"  main.rs: set_size_request={len(sizes)}, set_default_size={len(sizes2)}")
else:
    print("main.rs not found")