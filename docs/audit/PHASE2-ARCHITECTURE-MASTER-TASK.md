# Phase 2 — Architecture (MASTER TASK)

**Project:** Mark Linux 0.0.1_dev, build `1101126_1`  
**Base:** Customized Arch Linux  
**Desktop:** Hyprland (Wayland compositor)  
**Primary Language:** Rust  
**GUI Framework:** GTK4 / libadwaita (host compile gate: GTK4 dev libs not present on Windows host; code written for guest WSL Arch root build)

## A. Design Principles

1. **UI independent from system logic.** Every desktop app is a thin GTK4 frontend over a shared Rust backend library.
2. **No duplicated services.** One backend library per domain (power, input, wallpaper, package, network, bluetooth, audio, display, settings persistence).
3. **Real backends only.** All operations call real Linux APIs: systemd-logind D-Bus, Hyprland IPC, NetworkManager, BlueZ, PipeWire, Pacman, sysfs/procfs, XDG Desktop Portal.
4. **Graceful degradation.** Unsupported capabilities are disabled with a clear explanation, never falsely reported as working.
5. **Polkit for privilege.** Administrative operations (power actions, package install/remove, settings that write to /etc) go through polkit-authorized helpers; UI never runs as root.
6. **Configuration persistence.** User preferences stored under `/var/lib/marklinux/` and `~/.config/marklinux/` in key=value / JSON / TOML files.

## B. Module Boundaries (Cargo workspace)

```
mark-linux/
├── Cargo.toml                      # root workspace
├── shared/
│   ├── shared-ui/                  # GTK4 widgets: sidebar, breadcrumb, settings card, section header
│   ├── shared-services/            # D-Bus connection polkit runner, command runner, settings persistence
│   └── system-backend/             # low-level sysfs/procfs/D-Bus helpers shared by all backends
├── core/
│   ├── power-manager/              # EXISTS: power capabilities, settings, backend actions
│   ├── power-backend/              # NEW: systemd-logind D-Bus proxy wrapper + Hyprland IPC wrapper
│   ├── power-capabilities/         # NEW: capability detection (hibernate, swap, sleep states, logind)
│   ├── power-actions/              # NEW: shutdown, restart, sleep, suspend, hibernate, hybrid sleep, lock, logout
│   ├── power-dialog/               # NEW: confirmation dialog logic for shutdown/restart
│   └── power-settings/             # NEW: power settings persistence (lid, lid button, idle, sleep timeout)
│   ├── input-backend/              # NEW: libinput / Hyprland input config reader/writer
│   ├── mouse-manager/              # NEW: pointer speed, primary button, scroll speed, double-click
│   ├── context-menu/               # NEW: context menu model (desktop, file, app icon, taskbar)
│   └── wallpaper-manager/          # NEW: hyprpaper/swww wrapper, picker model, persistence
├── desktop/
│   ├── mark-settings/              # EXISTS (partial): GTK4 settings window
│   ├── mark-control-center/        # EXISTS (partial): GTK4 quick panel
│   ├── mark-launcher/              # NEW: Start Menu / Application Launcher (GTK4)
│   └── mark-store/                 # EXISTS (partial): Pacman frontend
├── windows/                        # EXISTS: Wine/Proton/PE/APK compatibility
└── android/                        # EXISTS: Waydroid APK manager
```

### Crate responsibilities

| Crate | Responsibility | UI dependency |
|-------|---------------|---------------|
| `shared-ui` | Reusable GTK4 widgets (sidebar, breadcrumb, section card, search field) | GTK4 only |
| `shared-services` | D-Bus polkit runner, key=value persistence, logging | None (std + zbus optional) |
| `system-backend` | Read sysfs/procfs, run system commands safely | None |
| `power-manager` | Power capabilities, settings load/save, action parsing | None |
| `power-backend` | systemd-logind D-Bus calls, Hyprland IPC calls | zbus |
| `power-capabilities` | Detect suspend/hibernate/sleep states, swap, logind, D-Bus | None |
| `power-actions` | Execute shutdown/restart/sleep/suspend/hibernate/lock/logout | `power-backend` |
| `power-dialog` | Confirmation logic for shutdown/restart | None |
| `power-settings` | Persist power button/lid/idle/sleep-timeout preferences | `power-manager` |
| `input-backend` | Read/write libinput and Hyprland input config | None |
| `mouse-manager` | Pointer speed, primary button, scroll speed, pointer theme | `input-backend` |
| `context-menu` | Menu model for desktop/file/app/taskbar right-click | None |
| `wallpaper-manager` | hyprpaper/swww wrapper, image picker model, persistence | None |
| `mark-settings` | GTK4 settings window, all categories | GTK4 + all backend crates |
| `mark-control-center` | GTK4 quick panel | GTK4 + power/audio/bluetooth/wifi backends |
| `mark-launcher` | GTK4 Start Menu, app grid, search, power options | GTK4 + desktop file parser |
| `mark-store` | Pacman backend + GTK4 search/install/remove/info | GTK4 + pacman CLI |

## C. Backend/UI separation rules

1. **Backend crates have no GTK4 dependency.** They expose plain Rust structs, enums, and `Result<T,String>` functions. Unit-testable without a display server.
2. **UI crates depend on backend crates.** A UI button calls `backend.shutdown()` or `backend.set_volume(50)`.
3. **Shared widgets live in `shared-ui`.** `mark-settings`, `mark-control-center`, `mark-launcher`, `mark-store` reuse sidebar, section card, search field, and settings row widgets.
4. **Privileged operations go through polkit.** The UI calls `pkexec mark-install --confirm-file <token>` for installation; power actions call `pkexec mark-power --action shutdown --yes` with a confirmation token.
5. **Settings persistence is atomic.** Write to temp file, rename over target. Never leave partial config.

## D. Data flow example (Power menu → shutdown)

```
User clicks "Shut Down" in Mark Settings
    → mark-settings calls power-actions::shutdown()
    → power-actions checks power-capabilities::shutdown_supported()
    → power-actions requests confirmation via power-dialog::confirm_shutdown()
    → UI shows confirmation dialog (Cancel / Confirm)
    → on Confirm: UI runs `pkexec mark-power --action shutdown --yes --confirm-file <token>`
    → mark-power validates token, calls power-backend::shutdown()
    → power-backend calls systemd-logind PowerOff via zbus D-Bus
    → systemd-loginitiates system shutdown
    → UI shows progress / result message
```

## E. Settings persistence format

Power settings (exists in `core/power-manager`):
```
/var/lib/marklinux/power-settings
auto-sleep-minutes=30
hibernate-enabled=true
confirm-shutdown=true
confirm-restart=false
lock-screen-enabled=true
lid-close-action=sleep
power-button-action=shutdown
idle-action=nothing
```

Mouse settings (new):
```
/var/lib/marklinux/mouse-settings
primary-button=left
pointer-speed=1.0
scroll-speed=10
scroll-direction=natural
double-click-speed=500
pointer-size=24
pointer-theme=Adwaita
mouse-acceleration=true
```

Wallpaper settings (new):
```
/var/lib/marklinux/wallpaper-settings
wallpaper=/usr/share/marklinux/wallpapers/marklinux-glass.png
wallpaper-mode=fill
slideshow=false
slideshow-interval=300
```

## F. Host compile gate (documented limitation)

- Host Windows MSVC Rust toolchain: `cargo check` passes for all non-GTK4 crates.
- `cargo test` blocked pre-link: resolved `link.exe` is Git/MSYS utility, not MSVC linker (`Access is denied`, OS error 5).
- GTK4 crates (`mark-settings`, `mark-control-center`, `mark-store`, `mark-mouse`) depend on `gtk4`, `glib`, `gio` crates which require system GTK4 libraries not installed on host.
- **All GTK4 UI code is written and syntax-checked logically, but compilation and GUI tests are gated on the WSL Arch root (`MarkLinuxBuildTools`) with GTK4 development libraries installed.**
- Pure-logic unit tests (power capabilities, settings parse/save, input validation, menu model) run in WSL Arch root.

## G. Phase 2 Conclusion

The architecture separates UI (GTK4) from system logic (Rust backends) with shared widgets and services. Power management backend already exists; mouse, wallpaper, context-menu, launcher, and shared-ui crates need creation. Phase 3 begins implementing the core system integration crates.
