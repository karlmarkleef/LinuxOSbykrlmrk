import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path

# Test reading mark-settings source files
src_dir = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings/src")
print(f"src dir exists: {src_dir.exists()}")

for rs_file in src_dir.glob("*.rs"):
    content = rs_file.read_text()
    print(f"\n{rs_file.name}: {len(content)} chars")
    # Check for UI construction patterns
    import re
    patterns = {
        "set_size_request": r'\.set_size_request\(',
        "set_default_size": r'\.set_default_size\(',
        "set_min_width": r'\.set_min_width\(',
        "set_min_height": r'\.set_min_height\(',
        "set_hexpand": r'\.set_hexpand\(',
        "set_vexpand": r'\.set_vexpand\(',
        "set_halign": r'\.set_halign\(',
        "set_valign": r'\.set_valign\(',
        "set_margin": r'\.set_margin',
        "set_hexpand_set": r'\.set_hexpand_set\(',
        "set_vexpand_set": r'\.set_vexpand_set\(',
        "GtkBox::new": r'GtkBox::new\(',
        "GtkBox::new": r'Box::new\(',
        "ScrolledWindow": r'ScrolledWindow',
        "Viewport": r'Viewport',
    }
    
    for name, pattern in patterns.items():
        matches = len(re.findall(pattern, content))
        if matches:
            print(f"  {name}: {matches} occurrences")