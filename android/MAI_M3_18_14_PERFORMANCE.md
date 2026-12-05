# MAI M3.18.14 — Performance and Resource Analysis

**Status:** PLANNED — BLOCKED BY SSH CONNECTIVITY  
**Date:** 2026-11-21  
**Dependency:** Android container not running (see M3.18.6)

---

## 1. Resource Metrics to Collect

| Metric | Status |
|--------|--------|
| Android container memory | NOT MEASURED |
| Android system service memory | NOT MEASURED |
| Idle CPU usage | NOT MEASURED |
| Application process memory | NOT MEASURED |
| Application launch time | NOT MEASURED |
| Runtime startup time | NOT MEASURED |
| FD count | NOT MEASURED |
| Graphics memory | NOT MEASURED |

---

## 2. Measurement Plan (After SSH Fix)

1. SSH into VM
2. Measure idle memory: `free -m`
3. Start Waydroid container
4. Measure container memory: `docker stats` or `lxc-info`
5. Install test APK
6. Measure application memory
7. Measure application launch time

---

## 3. Files Created

- `android/MAI_M3_18_14_PERFORMANCE.md` — this document

No source code changes.