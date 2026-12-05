# M4.16 — Upstream end-4/dots-hyprland Audit

**Project:** Mark Linux
**Milestone:** M4.16 — Legacy UI Purge + end-4 Hyprland Adoption + Complete LEOS UI Rebuild
**Audit date:** 2026-12-03
**Upstream repository:** `https://github.com/end-4/dots-hyprland`
**Clone location:** `build/upstream/dots-hyprland`

---

## 1. Executive Summary

The upstream project (display name internally referenced by its author as **illogical-impulse**) is a
Hyprland dotfiles repository whose current desktop foundation is built on **Quickshell** as the QtQuick
widget and shell framework.

Findings from the M4.16 Phase A audit:

1. The upstream repository uses the **current Quickshell-based implementation** on `main`. Archived or
   legacy widget frameworks (AGS, EWW) are **not** used as the primary implementation.
2. The upstream `main` branch requires **Hyprland 0.55 or newer** (the "Hyprland 0.55 update" / Luaification
   line). Mark Linux currently ships **Hyprland 0.57.2-2** in the Live RootFS — newer than the upstream
   requirement, so no compositor upgrade was performed or needed for version-number reasons.
3. Upstream declares **GPL-3.0** for the repository content.

This audit records the exact upstream revision, license, dependencies, component selection, and required
adaptations for Mark Linux integration.

---

## 2. Upstream Revision

| Field | Value |
|-------|-------|
| Repository | `end-4/dots-hyprland` |
| Branch | `main` |
| Upstream HEAD commit | `21733c3ca7f4edc20faafedea844dc96002c6f7f` |
| Commit subject | `gentoo: update to the latest version (#3771)` |
| Commit date | 2026-11-15T11:44:28+08:00 |
| Origin HEAD | `origin/main` |

---

## 3. License and Attribution

- License file: `LICENSE` — **GNU GPL v3** (Free Software Foundation, Version 3, 29 June 2007).
- Related license/provenance files under `licenses/` and `sdata/README.md`.
- Upstream attribution must be preserved when adopting or modifying upstream components. See
  `docs/M4.16/THIRD_PARTY_ATTRIBUTION.md`.

---

## 4. Required Dependencies

From `sdata/deps-info.md` and distribution package definitions:

- **Hyprland** — required compositor. Mark Linux ships `hyprland 0.57.2-2` (pacman local DB of the
  M4.15 Live RootFS).
- **Quickshell** — required widget/shell framework (current implementation). Upstream package:
  `illogical-impulse-quickshell-git` version `0.1.0-r9`, Quickshell commit
  `9b0f339b19057f4731bf3b48293307d7ef241671` (quickshell-mirror/quickshell), Qt6-based,
  feature flags: `HYPRLAND`, `HYPRLAND_IPC`, `HYPRLAND_GLOBAL_SHORTCUTS`, `HYPRLAND_FOCUS_GRAB`,
  `HYPRLAND_SURFACE_EXTENSIONS`, `SCREENCOPY_HYPRLAND_TOPLEVEL`; includes patch
  `quickshell-0.3.0-strict-aliasing.patch`.
- **Meta packages** (AUR/repo aggregates): `illogical-impulse-audio`, `-backlight`, `-basic`,
  `-fonts-themes`, `-hyprland`, `-kde`, `-portal`, `-python`, `-screencapture`, `-toolkit`, `-widgets`.
- **Actual packages:** `illogical-impulse-quickshell-git`, `illogical-impulse-bibata-modern-classic-bin`
  (icon theme), `illogical-impulse-microtex-git` (font rasterizer).
- Others: GTK/Qt theming (matugen, Kvantum, Material Adw), font configuration, wallpaper services,
  audio/backlight meta packages.

Mark Linux-specific adaptations are handled separately (LEOS Terminal, Mark Control Center, Mark Installer,
branding).

---

## 5. Hyprland Compatibility

- Upstream requirement: **Hyprland 0.55+** (current `main` line post-Luaification).
- Upstream README warning (lines 21–22, 46): "Hyprland 0.55 update: If your distro has not shipped
  Hyprland 0.55 and/or you're not ready for it, you should switch to the Pre-Hyprland Luaification release
  (or not update yet…). See the wiki for more info."
- Mark Linux status: `hyprland 0.57.2-2` present in the M4.15 Live RootFS (pacman local DB:
  `/var/lib/pacman/local/hyprland-0.57.2-2`). This is at/above the upstream requirement, so no compositor
  upgrade was performed during M4.16 Phase A; compatibility of the upstream Lua configuration with
  0.57.2 must be validated during Phase B (option availability checks).

---

## 6. Quickshell Version and Component Selection

- Quickshell shell component: `dots/.config/quickshell/ii/`.
- Selected components (adopted candidates for M4.16 integration):
  - Shell: `shell.qml`, `settings.qml`, `welcome.qml`.
  - Global state: `GlobalStates.qml`.
  - Panels: `panelFamilies/IllogicalImpulseFamily.qml`, `panelFamilies/WaffleFamily.qml`,
    `panelFamilies/PanelLoader.qml`.
  - Kill dialog: `killDialog.qml`; reload popup: `ReloadPopup.qml`.
  - Modules: `modules/common`, `modules/ii`, `modules/settings`, `modules/waffle`.
  - Services: LauncherApps, LauncherSearch, TaskbarApps, AppSearch, Notifications, TrayService, Network,
    BluetoothStatus, Audio, Brightness, Wallpapers, MaterialThemeLoader, SystemInfo, ResourceUsage, etc.
  - Scripts: colors, hyprland, images, keyring, musicRecognition, thumbnails, videos, cava; AI script
    under `scripts/ai`.
  - Assets/translations/defaults: icons, images, i18n files, defaults.

- **Not selected / not adopted as primary in M4.16 Phase A:**
  - AGS / EWW legacy implementations (explicitly not used by upstream main; not adopted).
  - Optional/not-yet-integrated services (weather, todos, translation, booru, etc.) — deferred, not activated.
  - AI integration service (`services/Ai.qml`) — adopted only if a real backend exists; M4.16 requires no
    fabricated AI capability.

---

## 7. Required Adaptations for Mark Linux (Phase B preview)

- Hyprland session configuration: upstream Lua under `dots/.config/hypr/hyprland/` merged into Mark Linux
  `hyprland.lua` (Wayland-native Lua layout).
- Quickshell autostart/session integration with SDDM and systemd user services.
- Theme: wallpaper-driven Material theme generation via `MaterialThemeLoader` + `matugen` templates.
- Branding: Mark Linux identity layered over upstream design (Mark Control Center, Installer, LEOS Terminal,
  About, logo `assets/branding/original/mark-linux-original.jpg`).
- Backend: Rust services remain responsible for system operations; Quickshell owns shell/widgets.

---

## 8. Audit Conclusion

- Upstream is **Quickshell-first** and suitable as the M4.16 desktop foundation candidate.
- The current upstream revision integrates cleanly at the configuration level with the requirement set
  documented above.
- Mark Linux compatibility work (Phase B) must not blindly upgrade Hyprland; the existing 0.57.2 will be
  validated against upstream config instead.

---

*Next: `docs/M4.16/LEGACY_UI_REMOVAL_REPORT.md` (Phase D input) after Phase B integration and Phase C work.*
