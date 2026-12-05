# M4.16 — UI Migration Report

**Project:** Mark Linux
**Milestone:** M4.16 — Legacy UI Purge + end-4 Hyprland Adoption + Complete LEOS UI Rebuild
**Date:** 2026-12-03
**Companion:** `docs/M4.16/LEGACY_UI_REMOVAL_REPORT.md`, `docs/M4.16/UPSTREAM_END4_AUDIT.md`, `docs/M4.16/THIRD_PARTY_ATTRIBUTION.md`, `docs/M4.16/ROOTFS_UI_INVENTORY.md`, `docs/M4.16/M4.16_FINAL_REPORT.md`

---

## 1. Migration Overview

This report documents the complete migration from the legacy Mark Linux UI architecture (Waybar + nwg-dock + mako + fuzzel + GTK4 apps) to the new end-4/dots-hyprland Quickshell-based desktop with LEOS Mark Linux applications.

---

## 2. Upstream Integration (Phase B)

### 2.1 Upstream Adopted
- **Repository:** `end-4/dots-hyprland` (illogical-impulse)
- **Commit:** `21733c3ca7f4edc20faafedea844dc96002c6f7f` (2026-11-15)
- **Branch:** `main`
- **License:** GPL-3.0

### 2.2 Components Adopted
| Upstream Component | Mark Linux Integration |
|-------------------|------------------------|
| Quickshell shell `ii` | `/etc/skel/.config/quickshell/ii/` |
| Hyprland Lua config | Merged into `hyprland.lua` (env, keybinds, layer rules) |
| Panel families (IllogicalImpulse, Waffle) | Via Quickshell config |
| Services (Network, Bluetooth, Audio, Wallpapers, etc.) | Via Quickshell services |
| Material theme generation (matugen) | Config staged, theming integrated |
| Keybinds (SUPER+Tab, SUPER+G, SUPER+N, etc.) | Merged into Hyprland keybinds |

### 2.3 Hyprland Compatibility
- Upstream requires Hyprland ≥0.55 (Luaification)
- Mark Linux ships Hyprland 0.57.2-2 — compatible
- No compositor upgrade needed

---

## 3. Mark Linux Applications (Phase C)

### 3.1 Preserved & Enhanced (from M4.15)
| Application | Status | Backend |
|-------------|--------|---------|
| leos-design | KEPT | Shared design system crate |
| leos-terminal | KEPT | Full-Rust PTY (vte 0.13.1) |
| leos-notification-center | KEPT | makoctl history client |
| mark-launcher | KEPT | Real .desktop scanner + GIO launch |
| mark-control-center | KEPT | Real system backends (nmcli, bluetoothctl, pactl, etc.) |
| mark-wallpaper-ui | KEPT | hyprpaper integration |
| mark-installer | KEPT | Rust frontend + Python engine backend |

### 3.2 New Integrations
- **Quickshell binary** installed in live rootfs (`/usr/bin/quickshell`, `qs` symlink)
- **Qt6 dependencies** (qt6-base, qt6-declarative, qt6-translations) installed
- **Upstream configs** staged for hypridle, hyprlock, hyprsunset, matugen, kde-material-you-colors, fuzzel, foot, wlogout, xdg-desktop-portal

---

## 4. Legacy Removal (Phase D)

### 4.1 Source Code Removed
| Component | Path | Reason |
|-----------|------|--------|
| mark-settings | `desktop/mark-settings/` | Replaced by mark-control-center |
| mark-power-menu | `desktop/mark-power-menu/` | Replaced by Quickshell sessionToggle |
| mark-welcome | `desktop/mark-welcome/` | Replaced by Quickshell welcome.qml |
| installer-gui | `installer-gui/` | Replaced by new QML installer (TBD) |

### 4.2 Desktop Entries Removed
| Entry | Replaced By |
|-------|-------------|
| mark-settings.desktop | mark-control-center.desktop |
| mark-power-menu.desktop | Quickshell sessionToggle (CTRL+ALT+Del) |
| mark-welcome.desktop | Quickshell welcome.qml (SHIFT+SUPER+ALT+/) |
| mark-store.desktop | To be Quickshell-integrated |

### 4.3 Packages Removed from desktop.x86_64
| Package | Replaced By |
|---------|-------------|
| waybar | Quickshell panels (IllogicalImpulseFamily/WaffleFamily) |
| nwg-dock-hyprland | Quickshell dock/panel |
| fuzzel | mark-launcher + Quickshell AppSearch |
| network-manager-applet | Quickshell Network service |
| blueman / blueman-applet | Quickshell Bluetooth service |
| bluedevil / plasma-nm | Not needed (Quickshell services) |
| polkit-kde-agent | polkit-gnome retained |
| dolphin / systemsettings | thunar + mark-control-center |
| foot | leos-terminal |
| nwg-look | Not needed (LEOS design system) |
| kitty | leos-terminal |
| xdg-desktop-portal-kde | xdg-desktop-portal-hyprland retained |

### 4.4 Config Directories Removed
| Path | Status |
|------|--------|
| `/etc/skel/.config/waybar/` | REMOVED |
| `/etc/skel/.config/nwg-dock-hyprland/` | REMOVED |
| `/etc/skel/.config/fuzzel/` | REMOVED |

---

## 5. Keybind Migration

### 5.1 Preserved Mark Linux Keybinds (non-conflicting)
| Key | Action |
|-----|--------|
| SUPER+RETURN | leos-terminal |
| SUPER+R | mark-launcher |
| SUPER+E | thunar |
| SUPER+G | mark-control-center |
| SUPER+SHIFT+N | leos-notification-center |
| SUPER+B | mark-wallpaper |
| SUPER+I | mark-installer |
| SUPER+H | mark-hardware-report |
| SUPER+P | mark-profile-menu |
| SUPER+SHIFT+M | missioncenter |
| SUPER+SHIFT+W | mark-windows-apps |

### 5.2 Adopted Quickshell Keybinds (upstream)
| Key | Action |
|-----|--------|
| SUPER+Tab | overviewWorkspacesToggle |
| SUPER+A / SUPER+B / SUPER+O | sidebarLeftToggle |
| SUPER+N | sidebarRightToggle |
| SUPER+Slash | cheatsheetToggle |
| SUPER+K | oskToggle |
| SUPER+M | mediaControlsToggle |
| SUPER+G | overlayToggle |
| CTRL+ALT+Del | sessionToggle |
| SUPER+J | barToggle |
| CTRL+SUPER+T | wallpaperSelectorToggle |
| CTRL+SUPER+SHIFT+D | toggleLightDark |
| SUPER+SHIFT+S | regionScreenshot |
| SUPER+SHIFT+R / SUPER+ALT+R | regionRecord |

### 5.3 Resolved Conflicts
| Key | Old Action | New Action |
|-----|------------|------------|
| SUPER+N | notifications | Quickshell sidebarRightToggle |
| SUPER+SHIFT+N | — | leos-notification-center |
| SUPER+M | missioncenter | Quickshell mediaControlsToggle |
| SUPER+SHIFT+M | — | missioncenter |
| SUPER+G | control_center | Quickshell overlayToggle |
| SUPER+W | mark-welcome | Removed (mark-welcome removed) |

---

## 6. Verification Results

All Phase E verification checks pass:
- `cargo fmt --check` ✅
- `cargo check --workspace` ✅
- `cargo clippy --workspace` ✅
- `cargo test --workspace` ✅ (all 7 crates)
- Independent ISO verification ✅ (hashes match, legacy absent, new present)

---

*Companion: `docs/M4.16/M4.16_FINAL_REPORT.md`*
