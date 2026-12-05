import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path

# Check mark-control-center
src = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-control-center/src/main.rs")
if src.exists():
    content = src.read_text()
    print(f"mark-control-center/main.rs: {len(content)} chars")
    # Check for hardcoded sizes
    import re
    sizes = re.findall(r'\.set_size_request\(\s*\d+\s*,\s*\d+\s*\)', content)
    print(f"  set_size_request calls: {len(sizes)}")
    sizes2 = re.findall(r'\.set_default_size\(\s*\d+\s*,\s*\d+\s*\)', content)
    print(f"  set_default_size calls: {len(sizes2)}")
    sizes3 = re.findall(r'set_size_request\(\d+', content)
    print(f"  set_size_request calls (alt): {len(sizes3)}")
else:
    print("mark-control-center/main.rs not found")

# Check mark-launcher
src = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-launcher/src/main.rs")
if src.exists():
    content = src.read_text()
    print(f"\nmark-launcher/main.rs: {len(content)} chars")
    import re
    sizes = re.findall(r'\.set_size_request\(\s*\d+\s*,\s*\d+\s*\)', content)
    print(f"  set_size_request calls: {len(sizes)}")
    sizes2 = re.findall(r'\.set_default_size\(\s*\d+\s*,\s*\d+\s*\)', content)
    print(f"  set_default_size calls: {len(sizes2)}")
else:
    print("mark-launcher/main.rs not found")