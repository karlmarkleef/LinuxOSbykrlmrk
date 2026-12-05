# MAI M3.1 — Clipboard Integration Report

## Executive Summary

This report documents the clipboard integration component for Milestone 3.1,
which provides bidirectional clipboard synchronization between Android
applications and the Linux desktop.

**Status: PARTIALLY IMPLEMENTED — DATA MODEL COMPLETE — BACKENDS STUBBED**

## 1. Current State

The `mai-clipboard-bridge` crate already exists with a complete data model and
sync orchestration, but the platform backends are stubs.

**File:** `android/mai-clipboard-bridge/src/lib.rs`, `android_clipboard.rs`,
`sync.rs`, `wayland_clipboard.rs`

## 2. Existing Components

### 2.1 ClipboardBridge

The main entry point with:
- `start()` / `stop()` — Sync loop at configurable interval
- `get_content()` — Reads from Wayland, then Android
- `set_content(content)` — Writes to both clipboards
- `ClipboardConfig` — Max size, sync interval, supported formats, sync direction,
  conflict resolution

### 2.2 Data Types

| Type | Description |
|------|-------------|
| `ClipboardContent` | Format, data, timestamp, source |
| `ClipboardFormat` | Text, Html, Image, UriList, Custom |
| `ClipboardSource` | Wayland, Android, Unknown |

### 2.3 Backends (STUBS)

| Backend | Status | Details |
|---------|--------|---------|
| `WaylandClipboard` | Stub | `get_content()` returns `None`, `set_content()` is no-op |
| `AndroidClipboard` | Stub | `get_content()` returns `None`, `set_content()` is no-op |
| `SyncManager::sync_once()` | No-op | No actual synchronization |

## 3. Missing Implementation

### 3.1 Wayland Clipboard

Needs implementation using `wayland-client`:
- Connect to Wayland display
- Create `wl_data_device_manager`
- Create `wl_data_device` for clipboard
- Implement `wl_data_offer` for receiving clipboard content
- Implement `wl_data_source` for providing clipboard content

### 3.2 Android Clipboard

Needs implementation via Android's clipboard service:
- Connect to Android's clipboard service (via binder or ADB)
- Implement `getPrimaryClip()` / `setPrimaryClip()`
- Handle `ClipData` with multiple items

### 3.3 Sync Logic

`SyncManager::sync_once()` needs to:
1. Read from both clipboards
2. Compare timestamps
3. Apply conflict resolution (newest wins)
4. Write the winner to the other clipboard
5. Detect and prevent sync loops (don't write what you just read)

## 4. WSL2 Limitations

- No Wayland compositor in WSL2 → Wayland clipboard backend cannot connect
- No Android system → Android clipboard service unavailable
- No D-Bus session bus → No clipboard change notifications
- Clipboard tests skip when services are unavailable

## 5. Security Considerations

- Clipboard is system-wide — any application can read/write it
- No per-application clipboard isolation in the current design
- Sensitive data (passwords, tokens) in clipboard is accessible to all apps
- MAI does not add additional isolation beyond what the OS provides

## 6. Tests

No unit tests exist yet for the clipboard bridge. Planned tests:

| Test | Covers | Status |
|------|--------|--------|
| `test_clipboard_text_round_trip` | Text format round-trip | NOT STARTED |
| `test_clipboard_unicode` | Unicode content | NOT STARTED |
| `test_clipboard_empty_content` | Empty content handling | NOT STARTED |
| `test_clipboard_size_limit` | Large content handling | NOT STARTED |
| `test_clipboard_sync_loop_prevention` | Sync loop prevention | NOT STARTED |

---

*Report generated: 2026-11-18*  
*MAI M3.1 Clipboard Report*
