# M4.18.9F.6 — MAI Runtime Contracts

This is a design contract and source review, not a statement that the runtime is operational. Paths/line references point to the inspected working-tree files.

## Component responsibilities

| Component | Contract |
|---|---|
| APK inspector | Parse archive safely; return actual package identity, version, ABI, requested permissions and unsupported-layout result with explicit errors |
| Package manager | Stage APK into the named Android runtime; invoke Android Package Manager; verify installed package metadata from Android itself; rollback failed install |
| Runtime manager | Discover configured runtime; start/stop container; report health and identity; fail closed if required controls are missing |
| Binder preflight | Diagnostic inspection of kernel/BinderFS/device/protocol only. It must be executed in the target container namespace for container claims; it is not transaction proof |
| Binder/Android health verifier | Separate authorized IPC transaction and service-manager check; produce run-scoped evidence; never mock success |
| App lifecycle driver | Accept launch only after runtime, Binder IPC and Android service health pass; return real operation outcome and recover app state on failures |
| Launcher registry | Expose only verified installed packages and real metadata; remove/update entries after package-manager confirmation |
| Graphics bridge | Own actual Android buffer/surface handoff and window lifecycle; a reserved LEOS window/surface ID alone is not proof of Android rendering |

## Required state contract

`mai-core` must not transition an app to `Running` when no concrete Android runtime driver exists. A failed start must leave a recoverable failed/stopped state, not remain `Starting`. Stop, pause and resume must reflect successful Android process/service operations; a local state-only update must not be advertised as controlling the Android process.

Before accepting app commands, runtime readiness must be a composed, fail-closed result:

1. Correct configured runtime/container identity and expected running kernel.
2. Container health and required namespaces/policies confirmed.
3. BinderFS mounted in the target namespaces; required devices exist with intended owner/mode.
4. Binder protocol probe passes; the result remains **protocol-only**.
5. A separately performed real Binder transaction passes.
6. Android service manager responds and required services are healthy.
7. Package Manager operations and app identity are verified against Android userspace.

Unknown/unavailable states fail closed. The current `BinderPreflight` can produce `ProtocolVerified` but never sets `IpcVerified` itself (`binder.rs:159-193,499-552`). It has no confirmed production caller in searched Rust paths; the example is diagnostic-only.

## Current source observations

- `mai-core/src/runtime_driver.rs:16-30` defines launch/stop/pause/resume/PID operations.
- `mai-android-runtime/src/lib.rs:317-355` launches with `lxc-attach ... am start`; `:467-504` stops through Android command path. No Binder preflight or health gate is present in these flows.
- `mai-core/src/lib.rs:596-606` permits state-only Start when no driver is configured and then transitions to `Running`; launch errors can return before recovery from `Starting`. This violates the target contract and needs a bounded source fix/review before product readiness claims.
- `mai-android-runtime/src/lib.rs:572-589` pause/resume update local state only, according to source review; actual Android process control is not established.
- `mai-package-manager/src/apk_installer.rs:80-183` reads one APK, runs `pm install -r`, then queries `pm list packages`; it uses placeholder metadata (`version_code=0`, empty permissions, SDK values 0, hardcoded `/data/app/`). The query's exit status is not checked and a missing result falls back to the requested package name while `installed=true` is returned. The package name extractor calls the AXML parser on the ZIP bytes and falls back to a generated `unknown.<uuid>` identity. Its module comment `:10-22` says split APKs are unsupported. Never treat these fields as inspected or Package-Manager-confirmed facts.
- `apk-installer/src/apk.rs:121-182` inspects ZIP central-directory names for native ABI entries and tries to extract the manifest package, but discards that package result. It returns `valid_apk=true` after its loop even if central-directory processing stopped early; manifest extraction/parsing errors are ignored. The parser does not extract version/versionCode, min/target SDK or permissions. `parse_manifest_package` parses only the package attribute and emits a debug dump to stderr (`:243-295`). Treat ABI coverage as a partial archive observation, not complete APK validation or compatibility proof.
- Package install stages the APK through `lxc-attach` to `/tmp/<filename>` and invokes `pm install -r`; a nonzero install command fails, but a failed install exits before temporary-file cleanup. On the success path, installed identity is not verified robustly. `remove_package` checks the uninstall command result but does not subsequently confirm package absence. These commands were inspected in source only; no Android Package Manager was run.
- `android/container-manager/README.md:5-16` describes an existing Waydroid lifecycle and says boot-service integration is planned. It is not proof of LEOS Option A container lifecycle integration.
- Lifecycle evidence: `mai-core/src/lib.rs:587-648` sets core state around the driver call. Start with no driver logs state-only and reaches `Running`; a launch error can leave `Starting`. Pause sets `Paused` before calling the driver; failures can leave it there. Resume can leave `Resuming` on failure. In `mai-android-runtime/src/lib.rs:317-355`, `am start` success is accepted even if PID parsing is absent; the runtime records its app info as Running. Its pause/resume methods at `:572-589` only mutate local state. Stop invokes `am force-stop` (`:467-504`) and later marks Stopped; no independent process-death confirmation is shown. These are source findings, not runtime observations.
- Graphics evidence has multiple levels. `mai-graphics-bridge/src/android_dmabuf.rs`, `android_listener.rs`, `service.rs` and the `present_dmabuf` path implement a host-side descriptor/SCM_RIGHTS receiver and Wayland buffer handoff. `mai-android-runtime/src/lib.rs:247-280` exposes `present_android_buffer`, and launch reserves an ID (`:438-455`) while stop tears down a created graphics surface (`:536-553`). This establishes source-level plumbing and a callable handoff, not a complete producer integration. Search of production Rust paths found no `AndroidDmabufListener::start*` caller and no Android-side producer in the repository. `mai-window-bridge/src/window_manager.rs:87-143` creates internal window/surface records; its Hyprland event handler explicitly says surface-to-window matching is not implemented. A real Wayland request/DMABUF import therefore does not yet prove that Android content is associated with, or visible in, the intended LEOS app window.

## Evidence classification (source review only)

| Capability | Classification | Evidence / limit |
|---|---|---|
| Binder preflight implementation | **Implemented, not runtime-verified** | Diagnostic code exists; no production lifecycle caller found. It does not perform Binder IPC. |
| MAI lifecycle orchestration | **Partially implemented** | Driver API and command paths exist, but missing-driver success and failure-state recovery violate the target contract. |
| Android launch/stop commands | **Implemented, not runtime-verified** | `am start` / `am force-stop` are issued via LXC attach in source; no actual target runtime operation was performed here. |
| Android pause/resume | **Not implemented as process control** | Runtime driver only changes its in-memory state. |
| APK ZIP/ABI inspection | **Partially implemented** | Classic ZIP central-directory walk and ABI name detection exist; completeness, integrity and compatibility are not established. |
| APK metadata / permissions / split sets | **Not implemented** | Required metadata is absent or placeholder; split support is explicitly out of scope in the current module. |
| PM install command path | **Implemented, not runtime-verified; confirmation gap** | Single APK staging and `pm install -r` command exist, but installed identity/result is not robustly confirmed. |
| DMA-BUF receive/import/Wayland handoff | **Implemented in source, not runtime-verified** | Receiver/service/presentation APIs exist. No production listener start or Android producer was found. |
| Android app-to-Hyprland window association | **Not implemented in inspected path** | Window event matching is explicitly a placeholder; window creation alone is not rendered-app evidence. |

## Required contracts and acceptance criteria for a future authorized implementation

### MAI lifecycle

- Missing driver, unhealthy container, failed Binder transaction, unavailable Android service manager or unknown readiness must return an error and must never produce `Running`.
- `Running` requires Android's activity/process manager to confirm the requested component started and a stable process identity (PID or an equivalent runtime token) to be queryable. An `am start` shell exit alone is insufficient.
- Every transition records its prior state and has an explicit failure outcome. Failed launch returns to a defined recoverable state (or `Crashed`) and cleans any partial audio/input/window/surface registration. Stop only reports `Stopped` after Android confirms process termination; if the selected Android version cannot implement pause/resume, return an explicit unsupported result and preserve truthful state.
- BinderPreflight is one diagnostic input. A distinct, separately verified gate must run the Binder transaction and service-manager checks in the target runtime/namespace and bind evidence to the runtime identity and attempt.

### APK pipeline

Required flow: `APK input → strict ZIP/AXML inspection → validation → permission review → MAI request → Android Package Manager → verified installed-package query → registry/launcher publication`.

- Parse and retain package name, version name/code, min SDK, target SDK, requested permissions and supported ABI entries from the actual APK. Mark unknown fields unknown; never synthesize success metadata.
- Reject malformed/truncated ZIP, invalid/missing manifest, unsupported ZIP64/encryption/compression layouts according to a documented policy, malformed binary XML, duplicate/ambiguous package identity, and ABI/SDK incompatibility. Validate bounds and integrity of all relevant entries. Detection must explicitly distinguish a monolithic APK from split APK/APKS input.
- Show requested permissions before installation and require an explicit user decision under the product permission policy.
- Stage bytes under a collision-safe path, check copy integrity, invoke the Android package manager, then query and compare package identity/version/signing/install state from Android. Only that confirmation may set `installed=true` and publish a launcher registry entry.
- On failure, clean staging data and preserve the pre-install app version/registry state. Update must have a defined rollback or recovery strategy; uninstall success must be followed by a query proving absence. Handle concurrent requests for the same package.

### Android graphics and per-app windows

- Select and document the Android producer path (SurfaceFlinger/BufferQueue or another supported Android graphics interface), and demonstrate the Android-side exporter. Define app, activity, LEOS window, Android surface and DMA-BUF identities plus ownership and teardown.
- Start and stop the host listener under the runtime lifecycle; authenticate/limit the Unix socket peer and validate descriptor dimensions, format, modifier, plane layout, fd type, synchronization/fence semantics and buffer lifetime before import.
- Associate each accepted Android surface with the correct Wayland surface and Hyprland window. Handle first frame, resize/configuration change, minimize, resume, app close/crash and backpressure without stale IDs or buffers.
- Report separate states for `window_created`, `buffer_received`, `buffer_imported`, and `frame_presented`. Do not report graphics PASS when only an empty window, reserved ID, synthetic test fd, or Wayland request exists.
- Minimum runtime acceptance: launch a real Android app; observe a changing real frame from that app inside its corresponding LEOS window; resize and minimize/resume it; close/relaunch it; confirm no stale surface/window/process state. Retain logs/screenshots tied to the same test run. Headless unit tests cannot satisfy this GUI acceptance.

These criteria are proposed acceptance requirements, not completed tests or authorization to implement them. A1.0 remains **NOT APPROVED**; no subsequent milestone is started by this revision.

These are inspected working-tree findings; no source was changed or built in F.6. Implement state/error fixes and real health-gate wiring only in an authorized source task, with tests and evidence; runtime operations still require A2–A4.
