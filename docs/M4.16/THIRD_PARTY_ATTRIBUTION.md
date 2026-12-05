# M4.16 — Third-Party Attribution

**Project:** Mark Linux
**Milestone:** M4.16 — Legacy UI Purge + end-4 Hyprland Adoption + Complete LEOS UI Rebuild
**Date:** 2026-12-03
**Upstream:** `end-4/dots-hyprland` (illogical-impulse)

---

## 1. Upstream License

- **License:** GNU General Public License v3.0 (`LICENSE`, FSF, Version 3, 29 June 2007).
- **Upstream revision adopted/audited:** `21733c3ca7f4edc20faafedea844dc96002c6f7f` (main, 2026-11-15).

## 2. Components Adopting Upstream Code

During M4.16, Mark Linux may adopt (modify + redistribute) upstream Quickshell-based components from
`end-4/dots-hyprland`, including but not limited to:

- Quickshell shell configuration and QML components under `dots/.config/quickshell/ii/`.
- Hyprland Wayland-native Lua configuration under `dots/.config/hypr/hyprland/`.
- Theme-related configuration (matugen, Kvantum, Material Adw, fonts).
- Panel families and widget modules.
- Scripts and services used by the shell.

## 3. Modifications Made for Mark Linux

- Mark Linux branding, application names, and identity layered over upstream components
  (Mark Control Center, Mark Installer, LEOS Terminal, Mark About page, Mark logo).
- Mark Linux backend integration (Rust services for system operations).
- Mark Linux session/autostart integration (SDDM, systemd user services, Hyprland session).

## 4. Required Attribution Obligations

When redistributing modified or integrated upstream components under GPL-3.0:

1. Preserve the upstream license text and copyright notices.
2. Include required license files in distributions.
3. Maintain source-code availability obligations for GPL-3.0 modifications.
4. Record upstream commit and modifications (see `docs/M4.16/UPSTREAM_END4_AUDIT.md`).
5. Include attribution in project documentation.

## 5. Not Adopted

- Archived AGS/EWW widget implementations are not adopted as primary implementations (upstream `main`
  is Quickshell-based).
- Optional upstream services not selected for Mark Linux integration (weather, todos, translation, etc.)
  are not activated.

---

*Companion: `docs/M4.16/UPSTREAM_END4_AUDIT.md`, `docs/M4.16/M4.16_FINAL_REPORT.md`.*
