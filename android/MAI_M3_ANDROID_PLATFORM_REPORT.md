# MAI M3 — Android Platform Report

## Executive Summary

This report documents the Android platform integration component of Milestone 3,
which manages the Waydroid/LXC container that hosts the Android system.

**Status: IMPLEMENTED (EXISTING) — INTEGRATION WITH M3 RUNTIME PLANNED**

The `mai-android-platform` crate already provides a solid container management
foundation. The M3 work connects this container host to the per-application
runtime (`mai-android-runtime`) so individual Android apps can be launched
within the container.

## 1. Existing Component: `mai-android-platform`

**Location:** `android/mai-android-platform/src/lib.rs` (+ container, image, network, properties, storage)

### 1.1 `AndroidContainerManager`

Responsibilities:
- `initialize()` — prerequisite checks (LXC, kernel modules), subsystem init,
  base image pull.
- `create_container(name)` — creates container with network + storage config.
- `start_container(id)` — sets up network, mounts storage, starts LXC container
  via `lxc-start`.
- `stop_container(id, timeout)` — graceful `lxc-stop`, cleanup network/storage.
- `destroy_container(id)` — stop + delete storage + cleanup network.
- `get_container_status(id)` / `list_containers()` — LXC-based status.
- `exec_command(id, command)` — `lxc-attach` command execution.
- `get_logs(id, tail)` — `lxc-log`.
- `snapshot_container` / `restore_snapshot`.

### 1.2 Supporting Managers

| Manager | Responsibility |
|---------|---------------|
| `NetworkManager` | Bridge creation, veth pairs, container network config |
| `StorageManager` | Overlayfs/btrfs/zfs storage volumes |
| `ImageManager` | Image pull/build (stubbed) |

### 1.3 Data Types

- `AndroidPlatformConfig` — container name, image, arch, memory, CPU, storage,
  GPU mode, network mode, bind mounts, environment.
- `ContainerState` — Created, Starting, Running, Paused, Stopping, Stopped,
  Failed, Destroyed.
- `ContainerStatus` — runtime status + resource usage.
- `ContainerInstance` — in-memory container record.

## 2. M3 Integration Points

### 2.1 Container → Per-App Runtime

`mai-android-runtime::AndroidRuntime` holds an optional
`Arc<AndroidContainerManager>` and uses it to:
- Launch apps via `am start` inside the container (`lxc-attach -n <name> -- am start ...`).
- Stop apps via `am force-stop` inside the container.

The container name is captured once at `with_container_manager()` construction.

### 2.2 State Mapping

| mai-android-platform | mai-android-runtime | mai-core |
|--------------------|---------------------|----------|
| Container Running | App process Running | `AppState::Running` |
| Container Stopped | App process Stopped | `AppState::Stopped` |

The container is a system-level host; per-app state is managed by
`mai-android-runtime`/`mai-core`.

## 3. WSL2 Limitations

- Waydroid/LXC containers require kernel modules and root privileges not
  available in WSL2.
- `lxc-create`/`lxc-start`/`lxc-stop` CLI tools may not be present.
- Container-related integration tests skip explicitly when LXC is unavailable.
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without
  the container.

## 4. Known Limitations

- `ImageManager::pull_image`/`build_image` are stubs (return defaults).
- `StorageManager` mount/unmount/delete are no-ops.
- Real container lifecycle (start/stop/destroy) requires LXC + root — not
  available in WSL2.

## 5. Files

| File | Status |
|------|--------|
| `android/mai-android-platform/src/lib.rs` | Existing (container manager) |
| `android/mai-android-platform/src/container.rs` | Existing |
| `android/mai-android-platform/src/image.rs` | Existing |
| `android/mai-android-platform/src/network.rs` | Existing |
| `android/mai-android-platform/src/properties.rs` | Existing |
| `android/mai-android-platform/src/storage.rs` | Existing |

No new files required for platform integration; `container_name()` getter was
added to `AndroidContainerManager` for use by `mai-android-runtime`.

---

*Report generated: 2026-11-18*  
*MAI M3 Android Platform Report*
