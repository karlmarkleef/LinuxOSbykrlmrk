# MAI Waydroid Migration Architecture

## Overview

This document describes the unified MAI architecture after migration to Waydroid + LXC integration model.

## Target Architecture

```
LEOS Desktop
    |
    v
MAI Integration Framework
    |
    +-- Runtime Orchestrator
    +-- Waydroid Adapter
    +-- APK Installer Bridge
    +-- Application Registry
    +-- Lifecycle Bridge
    +-- Permission Integration
    +-- Window Integration
    +-- Graphics Integration
    +-- Notification Bridge
    +-- File & Clipboard Bridge
    +-- Security Policy
    +-- Update & Recovery
    +-- Resource Manager
    +-- Diagnostics
    |
    v
Waydroid Client / Service
    |
    v
LXC Android Container
    |
    +-- Android Framework
    +-- ART
    +-- Binder
    +-- Android Package Manager
    +-- SurfaceFlinger
    |
    v
LEOS Linux Kernel
```

## Key Principles

1. **Waydroid owns the Android Runtime** - container lifecycle, app launch/stop, package management
2. **MAI orchestrates and integrates** - desktop integration, launcher, window management
3. **Android Package Manager is source of truth** for installed packages
4. **MAI Application Registry is a cache** - syncs from Android PM, never competes
5. **No VM, no emulator, no guest kernel** - Android shares LEOS kernel

## Module Classification

| Module | Classification | Rationale |
|--------|---------------|-----------|
| mai-core | KEEP | Orchestration layer; driver trait enables Waydroid swap |
| apk-installer | KEEP | Pure inspection/verification; no Waydroid equivalent |
| mai-package-manager | MODIFY | Transaction logic reusable; replace ApkInstaller backend with Waydroid |
| mai-security-manager | MODIFY | Split Android vs host integration permissions |
| mai-android-platform | REPLACE | Direct conflict — Waydroid owns container/network/storage/images |
| mai-android-runtime | REPLACE | Direct conflict — Waydroid owns app launch/stop via session |
| mai-graphics-bridge | MODIFY | Keep DMA-BUF/Wayland surface; consume Waydroid buffers |
| mai-window-bridge | MODIFY | Keep Hyprland IPC; map Waydroid foreign surfaces |
| mai-input-bridge | KEEP | uinput + Wayland input translation; compatible |
| mai-audio-bridge | KEEP | PipeWire + Android stream types; compatible |
| mai-clipboard-bridge | KEEP | Wayland + Android clipboard sync; compatible |
| mai-notification-bridge | KEEP | Freedesktop + Android notifications; compatible |
| mai-waydroid-adapter | NEW | Waydroid CLI/DBus abstraction; mock for offline testing |

## New Components

### mai-waydroid-adapter (`android/mai-waydroid-adapter/`)

Isolates all Waydroid CLI/DBus interaction. Provides:
- Version detection and compatibility checking
- Session lifecycle (start/stop/status)
- APK installation via `waydroid app install`
- App management via `waydroid app list/launch/remove`
- Property management via `waydroid prop get/set`
- Health monitoring
- Mock backend for offline unit testing

### Runtime Orchestrator (`mai-waydroid-adapter/src/runtime_orchestrator.rs`)

State machine for Waydroid session lifecycle:
- States: Uninitialized → Initializing → Ready → StartingSession → SessionRunning → StoppingSession → Ready | Failed → Shutdown
- Desired/Observed state separation
- Automatic recovery with bounded retry attempts
- Health monitoring integration

### Waydroid Package Backend (`mai-package-manager/src/waydroid_backend.rs`)

Implements `PackageBackend` trait using WaydroidAdapter:
- APK inspection via mark-apk-inspector
- Installation via Waydroid CLI
- Removal via Waydroid CLI
- Package queries via Waydroid CLI

## State Separation

| State Type | Owner | Description |
|------------|-------|-------------|
| Desired State | User/MAI | What is requested (session running, app launched) |
| Observed State | Waydroid | What Waydroid actually reports |
| Runtime State | MAI | Internal state (registry, bridges, orchestrator) |
| Android Session State | Waydroid/Container | Booted, PM ready, SurfaceFlinger ready |
| Application State | MAI (cache) | Per-app state synced from Android PM |

## Repository State

- **HEAD**: `9718e29918c74126348dea7b0d939dce3a088e07`
- **Branch**: `main`
- **Working tree**: Dirty (pre-existing changes + new migration code)
- **Android workspace**: 14 crates (was 15, removed mai-android-platform/mai-android-runtime, added mai-waydroid-adapter)

## Test Results

All tests pass across the entire Android workspace:
- mai-waydroid-adapter: 32 passed
- mai-package-manager: 56 passed + 1 ignored + 7 doctests
- mai-security-manager: 24 passed + 1 ignored
- apk-installer: 57 passed
- All other crates: pass
