# MAI M3 — Clipboard & Notifications Report

## Executive Summary

This report documents the clipboard and notification synchronization components
of Milestone 3, which bridge Android and the Linux desktop.

**Status: PARTIALLY IMPLEMENTED — DATA MODELS EXIST — REAL BACKENDS STUBBED**

Both `mai-clipboard-bridge` and `mai-notification-bridge` have complete data
models and sync orchestration, but their platform backends (Wayland clipboard,
Android clipboard service, D-Bus NotificationListenerService, Wayland
notification emission) are stubs that return no-op results.

## 1. Existing Component: `mai-clipboard-bridge`

**Location:** `android/mai-clipboard-bridge/src/lib.rs` (+ android_clipboard, sync, wayland_clipboard)

### 1.1 `ClipboardBridge`

- `start()` / `stop()` — sync loop at configurable interval.
- `get_content()` — reads from Wayland, then Android.
- `set_content(content)` — writes to both clipboards.
- `ClipboardConfig` — max size, sync interval, supported formats, sync direction,
  conflict resolution.

### 1.2 Data Types

- `ClipboardContent` — format, data, timestamp, source.
- `ClipboardFormat` — Text, Html, Image, UriList, Custom.
- `ClipboardSource` — Wayland, Android, Unknown.

### 1.3 Backends (Stubs)

| Backend | Status |
|---------|--------|
| `WaylandClipboard` | Stub — `get_content()` returns `None`, `set_content()` no-op |
| `AndroidClipboard` | Stub — `get_content()` returns `None`, `set_content()` no-op |
| `SyncManager::sync_once()` | No-op |

### 1.4 Isolation

Clipboard content carries a `source` field; no cross-app data leakage by design
(clipboard is system-wide, not per-app).

## 2. Existing Component: `mai-notification-bridge`

**Location:** `android/mai-notification-bridge/src/lib.rs` (+ android_listener, notification_manager, wayland_notifications)

### 2.1 Data Types (Complete)

- `AndroidNotification` — key, package_name, title, text, icon, actions,
  category, priority, visibility, flags, channel_id, etc.
- `NotificationChannel` — id, name, importance, vibration, sound.
- `NotificationAction` — action_id, title, action_type.
- Enums: `NotificationCategory`, `NotificationPriority`, `Visibility`,
  `ActionType`, `NotificationImportance`, `PlaybackState`.

### 2.2 Error Type

`NotificationBridgeError` uses `zbus::Error` (D-Bus) — indicates intended D-Bus
integration with Android's `NotificationListenerService`.

### 2.3 Backends (Stubbed)

Backend modules exist (`android_listener`, `notification_manager`,
`wayland_notifications`) but were not fully implemented — no real D-Bus listener
binding, no Wayland notification emission.

## 3. M3 Planned Work

### 3.1 Clipboard

Replace stubs with real backends:
- `WaylandClipboard` — Wayland data-device / primary selection via `wayland-client`.
- `AndroidClipboard` — Android clipboard service via JNI/native daemon.
- `SyncManager::sync_once()` — perform actual bidirectional sync with
  `NewestWins` conflict resolution.

### 3.2 Notifications

- `android_listener.rs` — bind to Android `NotificationListenerService` via
  D-Bus (`zbus`, already a dependency).
- `wayland_notifications.rs` — emit Wayland notifications (layer-shell surface
  or `org.freedesktop.Notifications`).
- Tag notifications with `package_name`; no cross-app data access.

## 4. WSL2 Limitations

- No Wayland compositor → clipboard/notification Wayland backends cannot connect.
- No Android system → Android clipboard/notification services unavailable.
- No D-Bus session bus with Android services → `zbus` connection fails.
- Integration tests skip explicitly when these are unavailable.

## 5. Known Limitations

- No real clipboard data transfer between Android and Linux.
- No real notification mirroring.
- Isolation boundaries documented but not enforced at the backend level (stubs).

## 6. Files

| File | Status |
|------|--------|
| `android/mai-clipboard-bridge/src/lib.rs` | Existing (bridge, stubs) |
| `android/mai-clipboard-bridge/src/android_clipboard.rs` | Existing (stub) |
| `android/mai-clipboard-bridge/src/sync.rs` | Existing (sync manager, no-op) |
| `android/mai-clipboard-bridge/src/wayland_clipboard.rs` | Existing (stub) |
| `android/mai-notification-bridge/src/lib.rs` | Existing (data model) |
| `android/mai-notification-bridge/src/android_listener.rs` | Existing (stub) |
| `android/mai-notification-bridge/src/notification_manager.rs` | Existing (stub) |
| `android/mai-notification-bridge/src/wayland_notifications.rs` | Existing (stub) |

---

*Report generated: 2026-11-18*  
*MAI M3 Clipboard & Notifications Report*
