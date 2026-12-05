import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from auto_repair_responsive_ui import FrameworkDetector, ResponsiveUIFixer, Application
from pathlib import Path

# Test the detector
detector = FrameworkDetector()

# Test all applications
apps_to_test = [
    "mark-settings",
    "mark-launcher",
    "mark-mouse",
    "mark-power-menu",
    "mark-control-center",
    "mark-store",
    "mark-wallpaper-ui",
    "mark-power-menu",
]

for app_name in apps_to_test:
    app_path = Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}")
    if app_path.exists():
        detections = detector.detect(Path(f"/mnt/h/LinuxOSbykrlmrk/desktop/{app_name}"))
        print(f"\n{app_name}:")
        for d in detections:
            print(f"  {d.framework.value}: {d.confidence:.2f} - {d.evidence[:3]}")
    else:
        print(f"{app_name}: NOT FOUND")

# Test installer
print("\n--- Installer ---")
installer_path = Path("/mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer")
if installer_path.exists():
    detections = FrameworkDetector().detect(installer_path)
    for d in detections:
        print(f"  {d.framework.value}: {d.confidence:.2f}")