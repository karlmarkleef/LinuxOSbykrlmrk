# Registry Source-of-Truth Policy

## Core Principle

**Android Package Manager is the source of truth** for whether a package is installed.

**MAI Application Registry is a cache and metadata store** for LEOS desktop integration. It synchronizes from Android PM but never competes with it.

## State Hierarchy

```
Source of Truth: Android Package Manager (inside Waydroid container)
    |
    v (sync via waydroid app list)
MAI Application Registry (cache + metadata for desktop)
    |
    v (read by)
LEOS Launcher (mark-launcher)
```

## Registry Responsibilities

| Responsibility | Description |
|---------------|-------------|
| Package cache | Cache installed package info from Android PM |
| Metadata storage | Store app labels, icons, categories, permissions |
| Launch eligibility | Track whether app is eligible to launch |
| Desktop entry | Generate `.desktop` files for LEOS Launcher |
| State tracking | Install/Update/Uninstall/Failed states |
| ABI metadata | Record native architecture requirements |

## Registry Limitations

| Limitation | Description |
|------------|-------------|
| Not source of truth | Registry entry ≠ package installed |
| Can go stale | Registry may lag behind Android PM |
| No fabrication | Unknown metadata stored as unknown, never guessed |
| Drift detection | Must periodically re-sync from Android PM |

## Sync Operations

### On Install
1. APK inspected and verified locally
2. `waydroid app install` delegates to Android PM
3. Android PM confirms installation
4. MAI Registry: `commit_fresh_install()` → `Installed` state

### On Update
1. Verify new version with Android PM first
2. `waydroid app install -r` delegates to Android PM
3. Android PM confirms update
4. MAI Registry: `commit_verified_install()` → updates metadata, keeps original install time

### On Removal
1. `waydroid app remove` delegates to Android PM
2. Android PM confirms removal
3. MAI Registry: entry removed or set to `NotInstalled`

### On Drift Detection
1. Periodic `waydroid app list` compared with Registry
2. Packages in Android PM but not Registry → add to Registry
3. Packages in Registry but not Android PM → mark as `NotInstalled`
4. Version mismatches → update Registry metadata

## Entry States

| State | Meaning | Transition To |
|-------|---------|---------------|
| `NotInstalled` | Not installed | `Installing` |
| `Installing` | Installation in progress | `Installed` or `Failed` |
| `Installed` | Confirmed installed by Android PM | `Updating`, `Uninstalling`, `NotInstalled` |
| `Failed(reason)` | Installation failed | `Installing` (retry) |
| `Updating` | Update in progress | `Installed` or `Failed` |
| `Uninstalling` | Removal in progress | `NotInstalled` |

## Key Guarantees

1. **No phantom entries**: Registry never claims a package is installed when Android PM says it isn't
2. **No silent drift**: Periodic re-sync detects and corrects divergence
3. **No fabrication**: Unknown metadata is stored as unknown, never inferred
4. **Atomic updates**: Registry changes use crash-safe persistence with rollback

## Testing

Unit tests verify:
- Registry persistence with crash safety
- Cross-process file locking
- Cancel-before-commit rollback
- Commit-after-rename durability
- Duplicate package detection
- Stale entry handling

**Runtime sync tests require Waydroid** and are NOT VERIFIED in this milestone.
