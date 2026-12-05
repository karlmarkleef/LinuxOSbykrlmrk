import sys
sys.path.insert(0, "/mnt/h/LinuxOSbykrlmrk")
from auto_repair_responsive_ui import FrameworkDetector
from pathlib import Path

detector = FrameworkDetector()
detections = detector.detect(Path("/mnt/h/LinuxOSbykrlmrk/desktop/mark-settings"))
print(f"Detections: {len(detections)}")
for d in detections:
    print(f"  {d.framework.value}: {d.confidence:.2f} - {d.evidence[:3]}")