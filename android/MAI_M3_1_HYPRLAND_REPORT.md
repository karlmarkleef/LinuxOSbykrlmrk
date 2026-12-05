# MAI M3.1 — Hyplaland IPC Report

## Executive Summary

This report documents the Hyprland IPC implementation for Milestone 3.1,
which establishes real communication between MAI and the Hyprland compositor
via its Unix domain socket IPC interface.

**Status: IMPLEMENTED — COMPILATION VALIDATED — UNIT TESTS PASSING — PHYSICAL VALIDATION PENDING**

## 1. Architecture

The Hyprland IPC client (`HyprlandIPC`) connects to the Hyprland compositor's
Unix domain socket and provides:

- **Connection**: Real connection to `/run/user/<UID>/hypr/<instance>/ .socket.sock`
- **Command dispatch**: Send `dispatch <command>` and receive replies
- **Configuration queries**: Send `getoption <option>` and receive replies
- **Event subscription**: Subscribe to window events (`window`, `activewindow`,
  `workspace`, `fullscreen`, `movewindow`, `changewindowtitle`, etc.)
- **Event parsing**: Parse raw IPC event lines into structured `HyprlandEvent`
  enum values

## 2. Files

| File | Status |
|------|--------|
| `android/mai-window-bridge/src/hyprland_ipc.rs` | **NEW** — Real Hyprland IPC client |
| `android/mai-window-bridge/src/window_manager.rs` | **MODIFIED** — IPC integration, window address mapping |
| `android/mai-window-bridge/src/lib.rs` | **MODIFIED** — Added `pub mod hyprland_ipc` |

## 3. Design Decisions

### 3.1 Socket Path Detection

The IPC client auto-detects the Hyprland instance from the
`HYPRLAND_INSTANCE_SIGNATURE` environment variable and constructs the socket
path at `/run/user/<UID>/hypr/<signature>/.socket.sock`. This matches Hyprland's
actual socket layout.

### 3.1 Command Protocol

All commands follow the Hyprland IPC protocol:
- `dispatch <command>` — Dispatch a Hyprland command (e.g. `focuswindow`,
  `killwindow`, `movewindow`, `fullscreen`)
- `getoption <option>` — Query a compositor option
- `subscript <event>` — Subscribe to async events

### 3.1 Event Parsing

Hyprland event lines are parsed from the `event>>data` format into structured
`HyprlandEvent` enum values:
- `WindowOpen { address }` — New window opened
- `WindowClose { address }` — Window closed
- `ActiveWindow { address }` — Window focus changed
- `Workspace { id }` — Workspace changed
- `Fullscreen { address, state }` — Fullscreen state changed
- `MoveWindow { address, workspace }` — Window moved
- `ChangeWindowTitle { address, title }` — Window title changed
- `Other { raw }` — Unknown event types

### 3.1 Thread Safety

The `HyprlandIPC` struct uses `Arc<RwLock<Option<StdUnixStream>>>` for the
underlying stream. `StdUnixStream` (std::os::unix::net::UnixStream) is
`Clone` via `try_clone()`, allowing multiple concurrent `send_command` calls.
The `subscribe` method spawns a background task that reads events from a
cloned stream.

## 4. WindowManager Integration

The `WindowManager` in `mai-window-bridge` now:

1. **Connects to Hyprland IPC** on first window creation (lazy initialization)
2. **Dispatches real commands** for window operations:
   - `killwindow address:<addr>` on window destruction
   - `focuswindow address:<addr>` on focus
   - `movewindow address:<addr> exact <x> <y>` on move
   - `fullscreen address:<addr> <0\|1>` on fullscreen toggle
3. **Tracks window addresses** mapping `WindowId` → Hyprland address
4. **Subscribes to window events** to observe compositor changes

## 4. WSL2 Limitations

- No Hyprland compositor in WSL2 → `HyprlandIPC::new()` returns
  `SocketNotFound` error
- Integration tests skip when no compositor is available
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work
  without the compositor

## 5. Tests

| Test | Covers | Result |
|------|--------|--------|
| `test_parse_hyprland_event_window_open` | Window open event parsing | PASS |
| `test_parse_hyprland_event_window_close` | Window close event parsing | PASS |
| `test_parse_hyprland_event_activewindow` | Active window event parsing | PASS |
| `test_parse_hyprland_event_workspace` | Workspace event parsing (JSON) | PASS |
| `test_parse_hyprland_event_fullscreen` | Fullscreen event parsing | PASS |
| `test_parse_hyprland_event_movewindow` | Move window event parsing | PASS |
| `test_parse_hyprland_event_other` | Unknown event pass-through | PASS |

## 6. Known Limitations

- Window address mapping from Wayland surface to Hyprland window address is
  not yet implemented (requires Wayland foreign surface integration)
- No automatic reconnection if the compositor restarts
- No batching of commands for efficiency

---

*Report generated: 2026-11-18*  
*MAI M3.1 Hyprland IPC Report*
