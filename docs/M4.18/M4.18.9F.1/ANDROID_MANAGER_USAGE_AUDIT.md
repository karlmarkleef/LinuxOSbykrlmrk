# M4.18.9F.1 — `mark-android-manager` usage audit

Architecture decision (M4.17.3): **custom Android Runtime (MAI + selected
AOSP components + custom LXC container), NOT stock Waydroid**. The script
`mark-android-manager` wraps upstream Waydroid and is therefore
**DEPRECATED** (see the deprecation notice added to both script copies).

All references found in the repo:

| # | File | Reference type | Runtime/build-time relevance | Replacement needed? | Consequence of removal |
|---|------|----------------|------------------------------|---------------------|------------------------|
| 1 | `android/container-manager/mark-android-manager` | Source copy of the script | Runtime: provides start/stop/status/init via `waydroid` CLI | Yes (see migration proposal in `F1_UPDATED_FINAL_STATUS.md`) | Waydroid-based management disappears; custom LXC/MAI management (mai-android-runtime, AndroidRuntimeDriver) remains the only path |
| 2 | `os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-android-manager` | Deployed copy inside the airootfs profile | Runtime: same wrapper, reachable via `mark-compat-center android-mgr` | Yes | Same as above for the ISO image copy |
| 3 | `os/arch-base/profiles/desktop/profiledef.sh:25` | Build profile permission entry (`[\"/usr/local/bin/mark-android-manager\"]="0:0:755"`) | Build: installs a world-readable/executable symlink into the profile rootfs | Yes | Removal requires a profile rebuild (not done in this phase) |
| 4 | `os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-compat-center:182` | Runtime dispatch (`exec mark-android-manager status`) | Runtime: `mark-compat-center android-mgr` calls it | Yes | Replace with MAI runtime status query in a future milestone (after MAI runtime backend exists) |
| 5 | `android/container-manager/README.md` | Documentation of the script | Documentation | Yes | Update status to DEPRECATED |
| 6 | `android/package-manager/README.md:40` | Documentation ("Waydroid container must be running (mark-android-manager start)") | Documentation | Yes | Update to point at the custom LXC/MAI container |
| 7 | `android/binder-bridge/README.md:11` | Documentation ("binder_linux kernel module loading is handled by mark-android-manager") | Documentation | Yes | Binder device setup is handled by LEOS/Binder integration, not this script |
| 8 | `docs/DEVELOPMENT_STATUS.md:17` | Documentation | Documentation | Yes | Update status |
| 9 | `docs/audit/PHASE1-INITIAL-AUDIT-MASTER-TASK.md:38` | Historical audit record | Historical | No (do not modify records) | N/A |
| 10 | `docs/M4.15/M4.15_INITIAL_AUDIT.md:249` | Historical audit record | Historical | No (do not modify records) | N/A |
| 11 | `docs/M4.17/M4.17.3_LEOS_CUSTOM_ANDROID_RUNTIME_ARCHITECTURE.md:43` | Architecture decision record | Historical/decision | No (decision record, do not modify) | N/A |

## Migration proposal (safe future removal)

1. Replace the `mark-compat-center` dispatch for `android-mgr` with a call to
   the MAI AndroidRuntimeDriver status API (or remove the command).
2. Remove the `profiledef.sh` permission entry and the airootfs copy.
3. Remove `android/container-manager/` (the whole directory is Waydroid-only).
4. Update the affected READMEs and this audit document.

No script or copy was deleted in M4.18.9F.1; deprecation notices were added to
both script copies.
