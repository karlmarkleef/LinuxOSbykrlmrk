# Phase 1 — Initial Audit (MASTER TASK)

**Project:** Mark Linux 0.0.1_dev, build `1101126_1`  
**Base:** Customized Arch Linux  
**Desktop:** Hyprland  
**UI Shell:** LEOS Shell  
**Primary Language:** Rust  
**Root:** `H:\LinuxOSbykrlmrk`

## A. Existing Components (verified present)

| Component | Status | Details |
|-----------|--------|---------|
| Hyprland | Present | `hyprland.lua` config at `os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua`; animations, blur, shadows, layer rules, keybindings |
| Waybar | Present in package list | Panel/dock integration |
| nwg-dock-hyprland | Present | Dock launched at Hyprland start |
| Fuzzel | Present | Application launcher (`Super+R`) |
| Thunar | Present | File manager (`Super+E`) |
| Foot | Present | Terminal (`Super+Enter`) |
| Mako | Present | Notification daemon |
| Hyprpaper | Present | Wallpaper service (`hyprpaper.conf`, IPC enabled) |
| NetworkManager | Present | Wi-Fi/Ethernet backend |
| BlueZ / bluetoothctl | Present | Bluetooth backend |
| PipeWire / WirePlumber | Present | Audio backend |
| pactl / brightnessctl | Present | Audio/brightness CLI |
| Polkit | Present | `49-marklinux-installer.rules` for installer backend |
| XDG Desktop Portal | Present | `portals.conf` |
| systemd / D-Bus | Present | Base OS |
| Pacman | Present | Package management |
| mark-hardware-detect | Present | Rust crate, read-only hardware inventory, 8 unit tests pass |
| mark-power-manager | Present | Rust crate, logind D-Bus + Hyprland IPC, settings persistence, CLI |
| mark-control-center | Present | Rust crate, quick settings backend + GTK4 panel |
| mark-settings | Present | Rust crate, GTK4, System page + Power page + Personalization (wallpaper) |
| mark-store | Present | Rust crate, PacmanBackend trait + GTK4 search/install/remove/info |
| mark-mouse | Present | Rust crate, GTK4, selection rectangle + context menu (Copy/Clear) |
| mark-installer | Present | Python, privileged full-disk installer backend + Zenity GUI |
| mark-windows-vm / mark-windows-apps | Present | Windows compatibility via Wine/Proton |
| mark-android-launch / mark-android-manager | Present | Android via Waydroid |
| mark-apk-inspect | Present | Rust APK ABI inspector |

## B. Missing / Incomplete Functionality (per MASTER TASK)

| Required Feature | Current State | Gap |
|------------------|---------------|-----|
| Mark Settings full window | Partial | Power + Personalization pages exist; System page shows data. Missing: Display, Network & Internet, Bluetooth & Devices, Sound, Applications, Updates, Accounts, Privacy & Security, Accessibility categories. Search field, breadcrumb navigation, dark/light theme toggle not verified. |
| Control Center | Partial | Wi-Fi, Bluetooth, volume, brightness, battery, hibernate, lock. Missing: night light, airplane mode, compact responsive design verified. |
| Start Menu / Launcher | Missing | Uses upstream Fuzzel (`Super+R`) and nwg-dock. No Mark-specific Start Menu button/logo integrated into panel. |
| Desktop Icons | Missing | No desktop icon implementation in Hyprland config. |
| Taskbar / Panel | Partial | Waybar present but not themed/integrated as Mark Windows-like taskbar. |
| Mouse Interaction System | Partial | `mark-mouse` has selection rectangle + context menu skeleton. Missing: drag-and-drop real file ops, multi-selection, copy/cut/paste, rename, delete, properties, primary button swap, pointer speed settings. |
| Context Menus | Partial | `mark-mouse` context menu skeleton. Missing: desktop/file manager/app icon/taskbar right-click menus with real filesystem operations. |
| Power Management | Partial | Backend exists (shutdown, restart, suspend, hibernate, lock, logout). Missing: power settings UI (power button/lid/idle behavior), confirmation dialogs in UI, hybrid sleep, switch user. |
| Wallpaper Management | Partial | hyprpaper.conf sets fixed wallpaper. `mark-settings` Personalization page writes hyprpaper.conf. Missing: wallpaper picker UI, slideshow, per-monitor, preview, local image selection UI. |
| Display Settings | Missing | No resolution/refresh rate/monitor arrangement/scaling UI integrated with Hyprland. |
| Network & Internet Settings | Missing | No Wi-Fi/Ethernet/VPN settings UI integrated with NetworkManager. |
| Bluetooth & Devices Settings | Missing | No pairing/device management UI integrated with BlueZ. |
| Sound Settings | Missing | No volume/input/output/mic UI integrated with PipeWire. |
| Applications Settings | Missing | No installed apps/defaults/uninstall/startup UI. |
| Updates Settings | Missing | No check/download/install updates UI integrated with Pacman. |
| Accounts Settings | Missing | No user info/password/login preferences UI. |
| Privacy & Security Settings | Missing | No firewall/permissions/screen locking UI. |
| Accessibility Settings | Missing | No text scaling/cursor size/high contrast/reduced motion UI. |
| Mark Store | Partial | Backend exists; GUI exists but needs verification against real Pacman on guest. |
| File Manager integration | Present | Thunar installed but no Mark context menu integration. |
| Screen Locker | Partial | `hyprlock` referenced in power-manager but not verified installed/configured. |
| Clipboard manager | Missing | Not in package list. |
| Screenshot utility | Present | `grim`/`slurp` in package list. |

## C. Architecture Issues

- No shared Rust workspace / unified `Cargo.toml` at root; each crate is standalone.
- No shared UI library (`shared_ui`); each GTK4 app duplicates window boilerplate.
- No shared system backend library (`system_backend`); each app talks directly to D-Bus/CLI.
- `cargo test` blocked on host Windows (MSVC linker `link.exe` access denied); tests must run in WSL Arch root.
- GTK4 development libraries not available on host; GTK4 crate code cannot be compiled here.
- `windows/prefix-manager` manifest was broken (missing `src/main.rs`); fixed to library crate.

## D. Security / Privilege

- Polkit rule authorizes `mark-install` with `YES` for user `mark` (live session only).
- Installer `--yes` now requires one-time confirmation token (implemented).
- Root account locked in live session.
- Installer creates target user in `wheel` group with `sudoers.d/10-wheel`.

## E. Storage / Environment

- H: is primary workspace; C: minimized.
- `CARGO_TARGET_DIR` redirected to `builds/artifacts/arch-rust-baseline` in WSL Arch root.
- Rust tests run inside `MarkLinuxBuildTools` WSL distro.

## F. Phase 1 Conclusion

The project has meaningful Rust backend crates and a real installer, but the **desktop experience layer (Mark Settings categories, Control Center completeness, Start Menu, desktop icons, context menus, mouse settings, wallpaper UI, display/network/bluetooth/sound/updates/accounts settings) is largely missing or placeholder**. Implementation must proceed Phase 2→7 with shared Rust APIs, GTK4 GTK4 UI (compile-gated on host), and guest-side verification.
