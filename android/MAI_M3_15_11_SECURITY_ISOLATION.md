# MAI M3.15.11 — Security and Isolation

**Status:** PLANNED  
**Date:** 2026-11-20

---

## 1. Isolation Architecture

| Namespace | Purpose | Status |
|-----------|---------|--------|
| User namespaces | UID/GID mapping for container | PLANNED |
| PID namespaces | Process isolation | PLANNED |
| Mount namespaces | Filesystem isolation | PLANNED |
| Network namespaces | Network isolation | PLANNED |
| Cgroups | Resource limits | PLANNED |
| Seccomp | Syscall filtering | PLANNED |

## 2. Android Application Isolation

- Android apps must NOT receive unrestricted access to Mark Linux host
- No host filesystem access for Android apps
- No unrestricted network access
- Binder permissions enforced per-app
- IPC authentication via SO_PEERCRED (MAI side) and Binder UID (Android side)

## 3. Security Boundaries

| Boundary | Enforcement |
|----------|-------------|
| Container ↔ Host | LXC/Waydroid container boundaries |
| App ↔ App | Android UID separation |
| App ↔ Host filesystem | Mount namespace isolation |
| App ↔ Host network | Network namespace isolation |
| MAI socket ↔ Agent | SO_PEERCRED UID verification |

## 4. Files Created

- `android/MAI_M3_15_11_SECURITY_ISOLATION.md` — this document

No source code changes in this phase.