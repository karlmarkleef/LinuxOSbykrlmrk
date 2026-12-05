import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from auto_repair_responsive_ui import FrameworkDetector, ResponsiveUIFixer, Application
from pathlib import Path

# Test the fixer on mark-settings
app_path = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings")
detector = FrameworkDetector()
detections = detector.detect(Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings"))

app = Application(name="mark-settings", path=Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings"))
app.framework_detections = detections
app.primary_framework = detections[0].framework if detections else None

# Collect source files (exclude target/ build directory)
for ext in [".rs", ".py", ".ui", ".xml"]:
    for f in app.path.rglob(f"*{ext}"):
        if "target" not in f.parts and ".git" not in f.parts:
            app.source_files.append(f)

print(f"Application: mark-settings")
print(f"Primary framework: {app.primary_framework}")
print(f"Source files: {len(app.source_files)}")
for f in app.source_files:
    print(f"  {f}")

# Run the fixer
fixer = ResponsiveUIFixer()
if app.primary_framework:
    fixes = fixer.fix(app, app.primary_framework)
    print(f"\nFixes applied: {len(fixes)}")
    for fix in fixes:
        print(f"  - {fix}")