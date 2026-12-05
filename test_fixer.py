import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from auto_repair_responsive_ui import FrameworkDetector, ResponsiveUIFixer, Application
from pathlib import Path

# Test the fixer on mark-settings
app_path = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings")
detector = FrameworkDetector()
detections = detector.detect(app_path)

app = Application(name="mark-settings", path=Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings"))
app.framework_detections = detections
app.primary_framework = detections[0].framework if detections else None

# Collect source files
for ext in [".rs", ".py", ".ui", ".xml"]:
    app.source_files.extend(app.path.rglob(f"*{ext}"))

print(f"Application: mark-settings")
print(f"Primary framework: {app.primary_framework}")
print(f"Source files: {len(app.source_files)}")
for f in app.source_files[:5]:
    print(f"  {f}")

# Run the fixer
fixer = ResponsiveUIFixer()
if app.primary_framework:
    fixes = fixer.fix(app, app.primary_framework)
    print(f"\nFixes applied: {len(fixes)}")
    for fix in fixes:
        print(f"  - {fix}")