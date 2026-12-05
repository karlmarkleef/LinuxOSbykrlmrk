# MAI M3.1 — Notification Integration Report

## Executive Summary

This report documents the notification integration component for Milestone 3.1,
which provides bidirectional notification synchronization between Android
applications and the Linux desktop (LEOS Shell).

**Status: PARTIALLY IMPLEMENTED — DATA MODEL COMPLETE — BACKENDS STUBBED**

## 1. Current State

The `mai-notification-bridge` crate already exists with a comprehensive data
model and error type, but the platform backends are stubs.

**File:** `android/mai-notification-bridge/src/lib.rs`, `android_listener.rs`,
`notification_manager.rs`, `wayland_notifications.rs`

## 2. Existing Components

### 2.1 Data Types

| Type | Description |
|------|-------------|
| `AndroidNotification` | Complete notification data (key, package, title, text, icon, actions, category, priority, etc.) |
| `NotificationChannel` | Channel configuration (id, name, importance, vibration, sound) |
| `NotificationAction` | Action button (id, title, type, data) |
| `NotificationCategory` | Alarm, Call, Email, Error, Event, Message, etc. |
| `NotificationPriority` | Min (-2) to Max (2) |
| `Visibility` | Public (1), Private (0), Secret (-1) |
| `NotificationFlags` | auto_cancel, ongoing, foreground_service, etc. |
| `NotificationImportance` | None (0) to Max (5) |

### 2.3 Backends (STUBS)

| Backend | Status | Details |
|---------|--------|---------|
| `android_listener` | Stub | No D-Bus listener binding |
| `notification_manager` | Stub | No notification management |
| `wayland_notifications` | Stub | No Wayland notification emission |

## 3. Missing Implementation

### 3.1 Android NotificationListenerService

Needs implementation via D-Bus (`zbus`):
- Connect to Android's `NotificationListenerService` over D-Bus
- Implement `NotificationListener` interface
- Receive `onNotificationPosted`, `onNotificationRemoved` callbacks
- Convert Android notifications to `AndroidNotification` structs

### 3.2 Wayland Notifications

Needs implementation for desktop notification display:
- Create Wayland notification surface (layer-shell or `xdg_toplevel`)
- Display notification title, text, icon
- Handle notification click actions
- Handle notification dismissal

### 3.3 LEOS Shell Integration

Forward notifications to the LEOS Shell notification interface:
- Map Android priority to LEOS Shell urgency
- Map Android category to LEOS Shell category
- Handle notification actions (button clicks)

## 4. WSL2 Limitations

- No Wayland compositor in WSL2 → Wayland notifications cannot be displayed
- No Android system → Android NotificationListenerService unavailable
- No D-Bus session bus → No D-Bus listener binding
- Notification tests skip when services are unavailable

## 5. Security Considerations

- Notifications may contain sensitive information (message content, OTPs)
- Notification content should not be logged or stored without user consent
- Android notifications may contain personal data from other apps
- MAI does not add additional filtering beyond what Android provides

## 6. Tests

No unit tests exist yet for the notification bridge. Planned tests:

| Test | Covers | Status |
|------|--------|--------|
| `test_notification_parsing` | Parse Android notification | NOT STARTED |
| `test_notification_update` | Notification update handling | NOT STARTED |
| `test_notification_dismissal` | Notification dismissal | NOT STARTED |
| `test_notification_app_association` | Package name association | NOT STARTED |

---

*Report generated: 2026-11-18*  
*MAI M3.1 Notification Report*
