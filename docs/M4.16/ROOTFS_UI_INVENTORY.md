# M4.16 — RootFS UI Inventory

**Project:** Mark Linux
**Milestone:** M4.16 — Legacy UI Purge + end-4 Hyprland Adoption + Complete LEOS UI Rebuild
**Date:** 2026-12-03
**ISO:** `builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.16.iso`
**SHA256:** `15fc75dce858d641030696c81b21513381d55cf890ef8e367ff50b5301275aed`
**Size:** 1,359,693,824 bytes

---

## 1. Desktop Applications (in Live RootFS)

### 1.1 Primary User-Facing Applications

| Application | Binary Path | Desktop Entry | Status |
|-------------|-------------|---------------|--------|
| leos-terminal | `/usr/bin/leos-terminal` | `leos-terminal.desktop` | ✅ Primary terminal |
| leos-notification-center | `/usr/bin/leos-notification-center` | `leos-notification-center.desktop` | ✅ Notification history |
| **leos-notepad (NEW)** | `/usr/bin/leos-notepad` | `leos-notepad.desktop` | ✅ Text editor |
| **leos-paint (NEW)** | `/usr/bin/leos-paint` | `leos-paint.desktop` | ✅ Image editor |
| **leos-screenshot (NEW)** | `/usr/bin/leos-screenshot` | `leos-screenshot.desktop` | ✅ Wayland capture + annotation |
| mark-launcher | `/usr/local/bin/mark-launcher` | `mark-launcher.desktop` | ✅ Application launcher |
| mark-control-center | `/usr/local/bin/mark-control-center` | `mark-control-center.desktop` | ✅ System settings |
| mark-installer | `/usr/local/bin/mark-installer` | `mark-installer.desktop` | ✅ OS installer |
| mark-wallpaper | `/usr/local/bin/mark-wallpaper` | `mark-wallpaper.desktop` | ✅ Wallpaper manager |
| mark-mouse | `/usr/local/bin/mark-mouse` | `mark-mouse.desktop` | ✅ Mouse configuration |

### 1.2 System Shell Components

| Component | Binary Path | Config Path | Status |
|-----------|-------------|-------------|--------|
| quickshell | `/usr/bin/quickshell` | `/etc/skel/.config/quickshell/ii/` | ✅ Primary shell |
| qs (symlink) | `/usr/bin/qs` | — | ✅ |
| Hyprland | `/usr/bin/Hyprland` | `/etc/skel/.config/hypr/hyprland.lua` | ✅ Compositor |
| hyprpaper | `/usr/bin/hyprpaper` | `/etc/skel/.config/hypr/hyprpaper.conf` | ✅ Wallpaper daemon |
| hypridle | `/usr/bin/hypridle` | `/etc/skel/.config/hypr/hypridle.conf` | ✅ Idle management |
| hyprlock | `/usr/bin/hyprlock` | `/etc/skel/.config/hypr/hyprlock.conf` | ✅ Lock screen |
| hyprsunset | `/usr/bin/hyprsunset` | (via Hyprland env) | ✅ Night light |
| mako | `/usr/bin/mako` | `/etc/skel/.config/mako/config` | ✅ Notification daemon |
| sddm | `/usr/bin/sddm` | `/etc/sddm.conf.d/autologin.conf` | ✅ Display manager |

### 1.3 Supporting Utilities

| Utility | Path | Purpose |
|---------|------|---------|
| qs | `/usr/bin/qs` | Quickshell CLI (symlink) |
| hyprctl | `/usr/bin/hyprctl` | Hyprland IPC |
| grim | `/usr/bin/grim` | Wayland screenshot capture (LEOS Screenshot) |
| slurp | `/usr/bin/slurp` | Region selection (LEOS Screenshot) |
| notify-send | `/usr/bin/notify-send` | Desktop notifications (libnotify) |
| wl-copy | `/usr/bin/wl-copy` | Wayland clipboard (wl-clipboard) |
| hyprpaper | `/usr/bin/hyprpaper` | Wallpaper daemon |
| hypridle | `/usr/bin/hypridle` | Idle daemon |
| hyprlock | `/usr/bin/hyprlock` | Lock screen |
| hyprsunset | `/usr/bin/hyprsunset` | Night light |
| makoctl | `/usr/bin/makoctl` | Notification control |
| brightnessctl | `/usr/bin/brightnessctl` | Brightness control |
| wpctl | `/usr/bin/wpctl` | WirePlumber audio control |
| nmcli | `/usr/bin/nmcli` | NetworkManager CLI |
| bluetoothctl | `/usr/bin/bluetoothctl` | Bluetooth CLI |
| pactl | `/usr/bin/pactl` | PulseAudio control |

---

## 2. Desktop Entries (in `/usr/share/applications/`)

| Entry | Exec | Categories | Status |
|-------|------|------------|--------|
| leos-terminal.desktop | leos-terminal | System;TerminalEmulator | ✅ |
| leos-notification-center.desktop | leos-notification-center | System;Utility | ✅ |
| **leos-notepad.desktop** | leos-notepad | Utility;TextEditor;GTK | ✅ |
| **leos-paint.desktop** | leos-paint | Graphics;2DGraphics;RasterGraphics;GTK | ✅ |
| **leos-screenshot.desktop** | leos-screenshot | Utility;Graphics;GTK | ✅ |
| mark-launcher.desktop | mark-launcher | System;Utility | ✅ |
| mark-control-center.desktop | mark-control-center | System;Settings | ✅ |
| mark-installer.desktop | mark-installer | System;Installer | ✅ |
| mark-wallpaper.desktop | mark-wallpaper | Graphics;Settings | ✅ |
| mark-mouse.desktop | mark-mouse | Settings;Hardware | ✅ |

**Removed (Legacy):**
- mark-settings.desktop ❌
- mark-power-menu.desktop ❌
- mark-welcome.desktop ❌
- mark-store.desktop ❌
- mark-power-menu.desktop ❌

---

## 3. Configuration Files (in `/etc/skel/.config/`)

| Directory | Status | Notes |
|-----------|--------|-------|
| hypr/ | ✅ | hyprland.lua, hyprpaper.conf, hypridle.conf, hyprlock.conf |
| quickshell/ii/ | ✅ | Full upstream illogical-impulse config |
| mako/ | ✅ | Notification daemon config |
| foot/ | ✅ | Terminal config (legacy, for foot if used) |
| gtk-3.0/ | ✅ | GTK3 theme |
| gtk-4.0/ | ✅ | GTK4 theme |
| xdg-desktop-portal/ | ✅ | hyprland-portals.conf |
| autostart/ | ✅ | mark-linux-welcome.desktop |
| fastfetch/ | ✅ | Fastfetch config |
| hypr/ | ✅ | Hyprland configs |
| matugen/ | ✅ | Material theme generation |
| kde-material-you-colors/ | ✅ | KDE theming |
| fuzzel/ | ✅ | Launcher config (upstream) |
| wlogout/ | ✅ | Logout menu config |

**Removed (Legacy):**
- waybar/ ❌
- nwg-dock-hyprland/ ❌
- fuzzel/ (old Mark Linux config) ❌

---

## 4. Quickshell Configuration (in `/etc/skel/.config/quickshell/ii/`)

### 4.1 Core Files
| File | Purpose |
|------|---------|
| shell.qml | Main shell entry point |
| settings.qml | Settings UI |
| welcome.qml | Welcome screen |
| GlobalStates.qml | Global state management |
| killDialog.qml | Kill dialog |
| ReloadPopup.qml | Config reload popup |
| .qmlformat.ini | QML formatting config |

### 4.2 Modules
| Module | Purpose |
|--------|---------|
| modules/common/ | Shared widgets (shapes, etc.) |
| modules/ii/ | Main illogical-impulse widgets |
| modules/settings/ | Settings panels |
| modules/waffle/ | Waffle panel family |

### 4.3 Panel Families
| Family | File |
|--------|------|
| IllogicalImpulseFamily | panelFamilies/IllogicalImpulseFamily.qml |
| WaffleFamily | panelFamilies/WaffleFamily.qml |
| PanelLoader | panelFamilies/PanelLoader.qml |

### 4.4 Services (Key)
| Service | Purpose |
|---------|---------|
| Audio.qml | Audio control (WirePlumber/PipeWire) |
| BluetoothStatus.qml | Bluetooth status |
| Network.qml | NetworkManager integration |
| Notifications.qml | Notification history |
| Wallpapers.qml | Wallpaper management |
| MaterialThemeLoader.qml | matugen theme generation |
| LauncherApps.qml | Application launcher data |
| LauncherSearch.qml | Application search |
| TaskbarApps.qml | Taskbar integration |
| TrayService.qml | System tray |
| SystemInfo.qml | System information |
| ResourceUsage.qml | CPU/RAM usage |
| HyprlandConfig.qml | Hyprland configuration |
| HyprlandData.qml | Hyprland workspace/window data |

### 4.5 Assets & Translations
| Path | Content |
|------|---------|
| assets/icons/ | SVG icons |
| assets/images/ | Background images |
| translations/ | 15 language files (en_US, de_DE, es_MX, etc.) |
| defaults/ | Default configurations |

---

## 5. Hyprland Configuration (in `/etc/skel/.config/hypr/`)

### 5.1 Key Files
| File | Purpose |
|------|---------|
| hyprland.lua | Main config (merged Mark Linux + upstream) |
| hyprpaper.conf | Wallpaper daemon config |
| hypridle.conf | Idle management |
| hyprlock.conf | Lock screen |
| hyprlock/ | Lock screen scripts and colors |

### 5.2 LEOS Screenshot Keybinds (added in M4.16)
| Key | Command |
|-----|---------|
| Print | `leos-screenshot` (open capture UI) |
| Shift+Print | `leos-screenshot --capture=region --clipboard` |
| Alt+Print | `leos-screenshot --capture=window --clipboard` |
| Ctrl+Print | `leos-screenshot --capture=fullscreen --clipboard` |

`SUPER+SHIFT+S` remains bound to the Quickshell screen snip for compatibility.

### 5.3 Key Environment Variables
| Variable | Value |
|----------|-------|
| qsConfig | "ii" |
| XDG_CURRENT_DESKTOP | "Hyprland" |
| XDG_SESSION_TYPE | "wayland" |
| QT_QPA_PLATFORM | "wayland;xcb" |
| COLOR_SCHEME | "prefer-dark" |
| GTK_THEME | "Adwaita" |

### 5.4 Layer Rules
| Namespace | Blur | Purpose |
|-----------|------|---------|
| quickshell:.* | ✅ | All Quickshell surfaces |
| quickshell:.* (popups) | ✅ | Quickshell popups |
| quickshell:background | ❌ | Background layer |
| mako | ✅ | Notification daemon |

---

## 6. Verified Absent (Legacy Cleanup Confirmed)

| Path | Status |
|------|--------|
| `/usr/share/applications/mark-settings.desktop` | ✅ Absent |
| `/usr/share/applications/mark-power-menu.desktop` | ✅ Absent |
| `/usr/share/applications/mark-welcome.desktop` | ✅ Absent |
| `/usr/share/applications/mark-store.desktop` | ✅ Absent |
| `/usr/local/bin/mark-settings` | ✅ Absent |
| `/usr/local/bin/mark-power-menu` | ✅ Absent |
| `/usr/local/bin/mark-welcome` | ✅ Absent |
| `/usr/local/bin/mark-store` | ✅ Absent |
| `/etc/skel/.config/waybar/` | ✅ Absent |
| `/etc/skel/.config/nwg-dock-hyprland/` | ✅ Absent |
| `/etc/skel/.config/fuzzel/` (old) | ✅ Absent |

---

## 7. Package List Summary (from `os/packages/desktop.x86_64`)

**Total Packages:** ~88 (down from ~113 in M4.15)

**Key Additions:**
- quickshell, qt6-base, qt6-declarative, qt6-translations
- hypridle, hyprlock, hyprpicker, hyprsunset
- cliphist, swappy, tesseract, tesseract-data-eng
- wlogout, wtype, ydotool, upower, wf-recorder
- imagemagick, libqalculate, ripgrep, jq, go-yq
- ttf-jetbrains-mono-nerd, ttf-material-symbols-variable-git, ttf-readex-pro, ttf-rubik-vf, ttf-twemoji
- adw-gtk-theme, breeze, breeze-plus, darkly
- fish, starship, eza, hyprshot, songrec, translate-shell
- bluedevil, plasma-nm, polkit-kde-agent, gnome-keyring, dolphin, systemsettings
- xdg-desktop-portal-kde

**Key Removals:**
- waybar, nwg-dock-hyprland, fuzzel, foot, kitty
- network-manager-applet, blueman, blueman-applet
- bluedevil, plasma-nm, polkit-kde-agent
- dolphin, systemsettings, nwg-look
- xdg-desktop-portal-kde
- nwg-dock-hyprland, nwg-look

---

*Companion: `docs/M4.16/M4.16_FINAL_REPORT.md`*
