# MAI M3.17.10 — End-to-End Integration Test

**Status:** PLANNED — BLOCKED BY SSH CONNECTIVITY  
**Date:** 2026-11-21  
**VM:** `marklinux-main` — Boots normally, SSH connectivity not verified

---

## 1. Test Sequence (Not Executed)

| Step | Description | Status |
|------|-------------|--------|
| 1 | Boot marklinux-main | PASS (emergency mode resolved) |
| 2 | Verify Linux networking | PARTIAL (DHCP works, SSH refused) |
| 3 | Verify Binder | NOT TESTED |
| 4 | Start Android container | NOT TESTED |
| 5 | Wait for Android boot completion | NOT TESTED |
| 6 | Verify Android system services | NOT TESTED |
| 7 | Connect MAI Runtime Manager | NOT TESTED |
| 8 | Inspect a sample APK | NOT TESTED |
| 9 | Install APK using Package Manager | NOT TESTED |
| 10 | Verify package registration | NOT TESTED |
| 11 | Request application launch | NOT TESTED |
| 12 | Verify Android application process | NOT TESTED |
| 13 | Verify graphics presentation | NOT TESTED |
| 14 | Verify application termination | NOT TESTED |
| 15 | Verify clean Android runtime shutdown | NOT TESTED |
| 16 | Reboot and repeat checks | NOT TESTED |

---

## 2. Acceptance Criteria (Not Met)

| Criterion | Status |
|-----------|--------|
| VM boots reliably | PASS |
| SSH works | BLOCKED (sshd starts but connection refused) |
| Kernel and Binder capabilities verified | BLOCKED |
| Android userspace starts | BLOCKED |
| Essential Android services verified | BLOCKED |
| MAI Runtime Manager communicates | BLOCKED |
| APK installed and registered | BLOCKED |
| Android application launched | BLOCKED |
| Android Agent deployment validated | SOURCE ONLY |
| Generic FD transfer tested | SOURCE/UNIT TESTED |
| Hyprland tested | SOURCE ONLY |
| Graphics limitations documented | SOURCE ONLY |

---

## 3. Files Created

- `android/MAI_M3_17_10_END_TO_END.md` — this document

No source code changes.