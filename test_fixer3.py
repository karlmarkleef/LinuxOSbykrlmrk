import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from auto_repair_responsive_ui import FrameworkDetector, ResponsiveUIFixer, Application
from pathlib import Path

print("Starting test...")

app_path = Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings")
detector = FrameworkDetector()
print("Detector created")

detections = detector.detect(Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings"))
print(f"Detections: {len(detections)}")

app = Application(name="mark-settings", path=Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings"))
app.framework_detections = detections
app.primary_framework = detections[0].framework if detections else None
print(f"Primary framework: {app.primary_framework}")

print("Collecting source files...")
for ext in [".rs", ".py", ".ui", ".xml"]:
    for f in app.path.rglob(f"*{ext}"):
        if "target" not in f.parts and ".git" not in f.parts:
            app.source_files.append(f)

print(f"Source files: {len(app.source_files)}")
for f in app.source_files[:5]:
    print(f"  {f}")

print("Creating fixer...")
fixer = ResponsiveUIFixer()
print("Fixer created")

if app.primary_framework:
    print("Running fixer...")
    fixes = fixer.fix(app, app.primary_framework)
    print(f"Fixes applied: {len(fixes)}")
    for fix in fixes:
        print(f"  - {fix}")