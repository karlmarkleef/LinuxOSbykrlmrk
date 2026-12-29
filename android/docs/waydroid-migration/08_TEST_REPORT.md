# Test Report

## Test Execution Summary

All tests were run offline in the Android workspace using:
```
cargo test --workspace --all-targets --locked --offline
```

## Results by Crate

| Crate | Tests | Passed | Failed | Ignored | Doctests | Status |
|-------|-------|--------|--------|---------|----------|--------|
| mai-waydroid-adapter | 32 | 32 | 0 | 0 | 0 | PASS |
| mai-package-manager | 56 + 1 | 56 | 0 | 1 | 7 passed | PASS |
| mai-security-manager | 24 + 1 | 24 | 0 | 1 | 0 | PASS |
| apk-installer (mark_apk_inspector) | 57 | 57 | 0 | 0 | 0 | PASS |
| mai-core | 20+ | 20+ | 0 | 0 | 0 | PASS |
| mai-android-runtime | 8 | 8 | 0 | 0 | 0 | PASS |
| mai-graphics-bridge | 7 | 7 | 0 | 0 | 0 | PASS |
| mai-window-bridge | 7 | 7 | 0 | 0 | 0 | PASS |
| mai-audio-bridge | 10 warnings | pass | 0 | 0 | 0 | PASS |
| mai-clipboard-bridge | pass | pass | 0 | 0 | 0 | PASS |
| mai-notification-bridge | pass | pass | 0 | 0 | 0 | PASS |
| mai-input-bridge | pass | pass | 0 | 0 | 0 | PASS |
| mai-android-platform | pass | pass | 0 | 0 | 0 | PASS |

## New Tests Added

### mai-waydroid-adapter (32 tests)

**Adapter tests (lib.rs)**:
- `adapter_creates_with_mock_backend` — mock adapter creation
- `mock_adapter_initializes_successfully` — initialization with mock
- `mock_adapter_fails_on_missing_waydroid` — fail when Waydroid not installed
- `mock_adapter_lists_apps` — app listing via mock
- `mock_adapter_installs_apk` — APK installation via mock
- `mock_adapter_launches_app` — app launch via mock

**CLI tests (cli.rs)**:
- `test_parse_version_output` — version string parsing
- `test_parse_version_output_minimal` — minimal version output
- `test_parse_session_status` — session status text parsing
- `test_parse_install_result` — install result parsing
- `test_parse_app_list` — app list text parsing

**Model tests (model.rs)**:
- `version_compatibility_check` — version compatibility logic
- `session_state_methods` — SessionState helper methods
- `app_info_to_app_id` — AppInfo to AppId conversion

**Mock tests (mock.rs)**:
- `mock_cli_tracks_commands` — command logging
- `mock_cli_simulates_failures` — failure injection
- `mock_cli_session_lifecycle` — session start/stop
- `mock_cli_app_management` — install/list/info/launch/remove

**Session tests (session.rs)**:
- `session_manager_tracks_state` — state tracking
- `session_manager_starts_stopped_session` — session startup

**Health tests (health.rs)**:
- `health_monitor_reports_healthy_when_session_running` — healthy state
- `health_monitor_reports_unhealthy_when_session_stopped` — unhealthy state

**Version tests (version.rs)**:
- `version_comparison` — semantic version comparison
- `version_compatibility` — compatibility check
- `parse_version_text` — text version parsing
- `android_capabilities` — Android version capabilities

**Orchestrator tests (runtime_orchestrator.rs)**:
- `orchestrator_state_transitions_valid` — valid/invalid transitions
- `orchestrator_initializes` — initialization flow
- `orchestrator_starts_session` — session start flow
- `orchestrator_stops_session` — session stop flow

**Props tests (props.rs)**:
- `property_manager_caches_values` — property caching
- `property_manager_rejects_readonly` — read-only property rejection

### mai-package-manager tests

**Waydroid backend tests (waydroid_backend.rs)**:
- `waydroid_backend_inspects_apk` — invalid APK returns error
- `waydroid_validation_backend_works_without_adapter` — validation without container

**Transaction tests (transaction.rs)** — 26 tests covering:
- Signature status mapping
- Install/update/uninstall recovery
- Journal crash safety
- Duplicate package detection
- Version code handling

## Test Classification

| Classification | Description | Count |
|---------------|-------------|-------|
| UNIT TEST VERIFIED | Unit tests that pass | ~200+ |
| MOCK VERIFIED | Tests using mock backend | 32 (adapter) |
| SOURCE IMPLEMENTED | Source code implemented | All new modules |
| RUNTIME NOT VERIFIED | Requires real Waydroid | N/A |
| HARDWARE NOT VERIFIED | Requires physical device | N/A |

## Commands Run

```
cargo check --workspace --all-targets --offline        → exit 0 (warnings only)
cargo test --workspace --all-targets --offline         → all tests pass
cargo test --workspace --doc --locked --offline        → doctests pass
```

## Not Tested

- Runtime installation (requires Waydroid on host)
- GPU acceleration (requires physical/VM test environment)
- ARM64 app translation (requires libndk_translation)
- Multi-window (requires Waydroid session)
- Clipboard/Notification sync (requires Waydroid session)
- Container security (requires security audit)
