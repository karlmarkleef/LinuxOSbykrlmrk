import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from pathlib import Path
import re

# Check installer GUI
gui_path = Path("/mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/gui.py")
if gui_path.exists():
    content = gui_path.read_text()
    print(f"gui.py: {len(content)} chars")
    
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
        "gtk.Window": r'gtk\.Window\(',
        "Gtk.Window": r'Gtk\.Window\(',
        "Gtk.ApplicationWindow": r'Gtk\.ApplicationWindow\(',
        "Gtk.ApplicationWindow": r'Gtk\.ApplicationWindow\(',
        "Gtk.Box": r'Gtk\.Box\(',
        "Gtk.Grid": r'Gtk\.Grid\(',
        "Gtk.ScrolledWindow": r'Gtk\.ScrolledWindow\(',
        "set_size_request": r'\.set_size_request\(',
        "set_default_size": r'\.set_default_size\(',
        "set_hexpand": r'\.set_hexpand\(',
        "set_vexpand": r'\.set_vexpand\(',
        "set_halign": r'\.set_halign\(',
        "set_valign": r'\.set_valign\(',
        "set_margin": r'\.set_margin',
        "set_hexpand_set": r'\.set_hexpand_set\(',
        "set_vexpand_set": r'\.set_vexpand_set\(',
    }
    
    for name, pattern in [
        ("set_size_request", r'\.set_size_request\('),
        ("set_default_size", r'\.set_default_size\('),
        ("set_hexpand", r'\.set_hexpand\('),
        ("set_vexpand", r'\.set_vexpand\('),
        ("set_halign", r'\.set_halign\('),
        ("set_valign", r'\.set_valign\('),
        ("set_margin", r'\.set_margin\('),
        ("gtk.Window", r'gtk\.Window\('),
        ("Gtk.Window", r'Gtk\.Window\('),
        ("Gtk.ApplicationWindow", r'Gtk\.ApplicationWindow\('),
        ("Gtk.ApplicationWindow", r'Gtk\.ApplicationWindow\('),
        ("Gtk.Box", r'Gtk\.Box\('),
        ("Gtk.Grid", r'Gtk\.Grid\('),
        ("Gtk.ScrolledWindow", r'Gtk\.ScrolledWindow\('),
    ]:
        matches = len(re.findall(pattern, content))
        if matches:
            print(f"  {name}: {matches} occurrences")