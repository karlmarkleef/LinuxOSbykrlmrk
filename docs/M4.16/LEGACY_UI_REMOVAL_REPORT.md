# M4.16 — Legacy UI Removal Report

**Project:** Mark Linux
**Milestone:** M4.16 — Legacy UI Purge + end-4 Hyprland Adoption + Complete LEOS UI Rebuild
**Date:** 2026-12-03
**Scope:** Inventory and classification of all user-facing UI components in the repository prior to and during M4.16.

---

## 1. Complete UI Component Inventory

### 1.1 Desktop Applications (in `desktop/`)

| Component | Path | Status | Classification | Notes |
|-----------|------|--------|----------------|-------|
| leos-design | `desktop/leos-design/` | **KEEP** | Design system | New shared LEOS design system (tokens, widgets, CSS) |
| leos-terminal | `desktop/leos-terminal/` | **KEEP** | Application | Full-Rust PTY terminal (vte 0.13.1), replaces `foot` |
| leos-notification-center | `desktop/leos-notification-center/` | **KEEP** | Application | makoctl-based notification history UI |
| mark-launcher | `desktop/mark-launcher/` | **KEEP** | Application | Rebuilt LEOS launcher (search, categories, recents, FlowBox) |
| mark-control-center | `desktop/mark-control-center/` | **KEEP** | Application | Rebuilt LEOS settings (9 pages, real backends) |
| mark-wallpaper-ui | `desktop/mark-wallpaper-ui/` | **KEEP** | Application | Rebuilt LEOS wallpaper UI (gallery, preview, hyprpaper) |
| mark-mouse | `desktop/mark-mouse/` | **KEEP** | Application/Backend | Mouse configuration (backend + UI) |
| mark-settings | `desktop/mark-settings/` | **REMOVE** | Legacy UI | Old GTK4 settings app (440×720 button grid), replaced by mark-control-center |
| mark-power-menu | `desktop/mark-power-menu/` | **REMOVE** | Legacy UI | Old power menu, replaced by Quickshell `sessionToggle` |
| mark-welcome | `desktop/mark-welcome/` | **REMOVE** | Legacy UI | Old welcome screen, replaced by Quickshell `welcome.qml` |
| mark-store | `desktop/mark-store/` | **MIGRATE** | Legacy UI | Flatpak store UI; backend reusable, UI to be Quickshell-integrated |

### 1.2 Installer

| Component | Path | Status | Classification | Notes |
|-----------|------|--------|----------------|-------|
| installer-gui | `installer-gui/` | **REPLACE** | Legacy UI | Old GTK4 installer (hardcoded, simulated progress), not in workspace. New QML installer to be built using existing Rust/Python backend. |

### 1.3 Desktop Entries (in `os/arch-base/profiles/desktop/airootfs/usr/share/applications/`)

| Entry | Status | Notes |
|-------|--------|-------|
| leos-terminal.desktop | **KEEP** | New LEOS terminal |
| leos-notification-center.desktop | **KEEP** | New notification center |
| mark-launcher.desktop | **KEEP** | New launcher |
| mark-control-center.desktop | **KEEP** | New control center |
| mark-installer.desktop | **KEEP** | New installer |
| mark-wallpaper.desktop | **KEEP** | New wallpaper UI |
| mark-mouse.desktop | **KEEP** | Mouse configuration |
| mark-settings.desktop | **REMOVE** | Old settings (replaced by mark-control-center) |
| mark-power-menu.desktop | **REMOVE** | Old power menu (replaced by Quickshell) |
| mark-store.desktop | **MIGRATE** | To be replaced by Quickshell-integrated store |
| mark-power-menu.desktop | **REMOVE** | Duplicate entry |

### 1.4 Shell Components

| Component | Status | Notes |
|-----------|--------|-------|
| Waybar (config + style) | **REPLACE** | Replaced by Quickshell panels (IllogicalImpulseFamily / WaffleFamily) |
| nwg-dock-hyprland | **REMOVE** | Replaced by Quickshell dock/panel |
| mako | **KEEP** | Notification daemon (used by leos-notification-center) |
| fuzzel | **REMOVE** | Replaced by mark-launcher + Quickshell AppSearch |
| hyprpaper | **KEEP** | Wallpaper daemon (used by mark-wallpaper-ui) |
| hypridle | **KEEP** | Idle management (upstream dependency) |
| hyprlock | **KEEP** | Lock screen (upstream config integrated) |
| hyprsunset | **KEEP** | Night light (upstream dependency) |
| nm-applet | **REMOVE** | Replaced by Quickshell Network service |
| blueman-applet | **REMOVE** | Replaced by Quickshell Bluetooth service |
| polkit-gnome-authentication-agent-1 | **KEEP** | System authentication agent |

---

## 2. Classification Summary

| Classification | Count | Components |
|----------------|-------|------------|
| **KEEP** (functional backend or new LEOS app) | 12 | leos-design, leos-terminal, leos-notification-center, mark-launcher, mark-control-center, mark-wallpaper-ui, mark-mouse, mako, hyprpaper, hypridle, hyprlock, hyprsunset, polkit agent |
| **MIGRATE** (valuable functionality, new UI) | 2 | mark-store (backend keep, UI migrate), installer backend (Rust/Python keep, UI replace) |
| **REPLACE** (old UI with new implementation) | 5 | mark-settings → mark-control-center, mark-power-menu → Quickshell session, mark-welcome → Quickshell welcome, Waybar → Quickshell panels, nwg-dock → Quickshell dock |
| **REMOVE** (obsolete, duplicated, unused) | 7 | mark-settings (src), mark-power-menu (src), mark-welcome (src), installer-gui (src), mark-settings.desktop, mark-power-menu.desktop, mark-welcome.desktop, fuzzel, nwg-dock, nm-applet, blueman-applet |

---

## 3. Removal Actions (Phase D)

### 3.1 Source Code Removal

The following source directories will be removed from the repository:

- `desktop/mark-settings/` — Old GTK4 settings application
- `desktop/mark-power-menu/` — Old power menu
- `desktop/mark-welcome/` — Old welcome screen
- `installer-gui/` — Old GTK4 installer (not in workspace)

### 3.2 Desktop Entry Removal

The following `.desktop` files will be removed from `os/arch-base/profiles/desktop/airootfs/usr/share/applications/`:

- `mark-settings.desktop`
- `mark-power-menu.desktop`
- `mark-welcome.desktop`

### 3.3 Package List Updates

The following packages will be removed from `os/packages/desktop.x86_64`:

- `nwg-dock-hyprland` (replaced by Quickshell dock)
- `fuzzel` (replaced by mark-launcher + Quickshell AppSearch)
- `waybar` (replaced by Quickshell panels)
- `nm-applet` / `network-manager-applet` (replaced by Quickshell Network service)
- `blueman` / `blueman-applet` (replaced by Quickshell Bluetooth service)
- `bluedevil` / `plasma-nm` (KDE Bluetooth/Network, not needed with Quickshell)

### 3.4 Config Removal

The following config directories will be removed from `etc/skel/.config/`:

- `waybar/` (replaced by Quickshell)
- `nwg-dock-hyprland/` (replaced by Quickshell)
- `fuzzel/` (replaced by mark-launcher + Quickshell)

---

## 4. Preserved Components (Do Not Delete)

### 4.1 Rust System Backends (All `core/*` and `shared/*`)

- `core/hardware-detect`, `core/context-menu`, `core/power-manager`, `core/wallpaper-manager`, `core/input-backend`, `core/mouse-manager`
- `core/mark-lvm-allocation`, `core/mark-storage-backend`, `core/mark-swap`, `core/mark-thin-pool-monitor`, `core/mark-snapshot-manager`, `core/mark-rollback-orchestrator`, `core/mark-recovery`, `core/mark-backup`, `core/mark-recovery-usb`
- `shared/system-backend`, `shared/shared-services`

### 4.2 MAI Source Code and Documentation

- `android/` (entire MAI workspace)
- `android/MAI/docs/M3.7/` through `M3.20/` (all historical reports)
- `docs/M4.15/MAI_IMPLEMENTATION_AUDIT.md`, `docs/M4.15/MAI_ROADMAP.md`

### 4.3 Project Documentation and Historical Artifacts

- All `docs/M4.*` reports
- All previous ISO files in `builds/iso/`
- All forensic/build logs in `build/forensics/`

### 4.4 Required Branding Assets

- `assets/branding/original/mark-linux-original.jpg`

### 4.5 Tests

- All unit and integration tests that validate preserved backend behavior

---

## 5. Migration Status

| Component | Old Implementation | New Implementation | Status |
|-----------|-------------------|-------------------|--------|
| Design System | Per-app CSS | `leos-design` (shared) | ✅ Complete |
| Terminal | `foot` | `leos-terminal` | ✅ Complete |
| Notifications | `mako` only | `leos-notification-center` + `mako` | ✅ Complete |
| Launcher | `fuzzel` | `mark-launcher` | ✅ Complete |
| Wallpaper | `mark-wallpaper` (old) | `mark-wallpaper-ui` | ✅ Complete |
| Control Center | `mark-settings` (button grid) | `mark-control-center` (9 pages) | ✅ Complete |
| Installer UI | `installer-gui` (GTK4) | New QML (TBD) | 🔄 Planned |
| Power Menu | `mark-power-menu` | Quickshell `sessionToggle` | 🔄 Planned |
| Welcome Screen | `mark-welcome` | Quickshell `welcome.qml` | 🔄 Planned |
| App Store | `mark-store` | Quickshell-integrated | 🔄 Planned |
| Status Bar | `waybar` | Quickshell panels | 🔄 Planned |
| Dock | `nwg-dock-hyprland` | Quickshell dock | 🔄 Planned |

---

## 6. Next Steps

1. **Execute source removals** (Section 3.1)
2. **Execute desktop entry removals** (Section 3.2)
3. **Update package list** (Section 3.3)
4. **Remove obsolete configs** (Section 3.4)
5. **Build QML-based Control Center pages** for Mark Linux-specific settings
6. **Build QML-based Installer UI** using existing Rust/Python backend
7. **Integrate LEOS Terminal** as primary terminal
8. **Verify RootFS** contains only new UI components
9. **Build and inspect M4.16 ISO**

---

*This report documents the state before Phase D execution. Actual removals will be recorded as they are performed.*
