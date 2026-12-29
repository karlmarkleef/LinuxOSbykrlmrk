# M4.18.9F.7 — Remediation Status

**Updated:** 2026-12-09  
**Result:** **PARTIAL — source changes prepared; tests blocked before compilation; runtime acceptance not authorized/verified.**  
**Approval:** A1.0 remains **NOT APPROVED**.

## Baseline and scope

- Repository: `H:/LinuxOSbykrlmrk`; branch `main`; HEAD before and after: `9718e29918c74126348dea7b0d939dce3a088e07`.
- The working tree was already heavily modified and contained user files in every affected subsystem. Those files were preserved; no reset, clean, stash, commit, or push occurred.
- F.7 changed code and tests only within the MAI lifecycle, APK inspector/installer, and graphics descriptor/listener validation scope. It did not start Android, LXC, BinderFS, a VM, WSL, or any device/runtime.

## MAI lifecycle — source implementation; runtime not verified

**VERIFIED by source inspection:**

- Missing driver fails closed. `AppCommand::SetState`, suspend and restore do not mutate lifecycle state.
- `AppHandle.state` and authoritative runtime info are private; callers receive snapshots. `set_state` is crate-private, closing direct external state mutation.
- Lifecycle operations finalize state in a detached task so canceling the waiting caller does not abort the backend operation mid-transition. The canceled caller gets no eventual result and must inspect later state/events.
- Launch requires a positive PID. The Android driver requires `am start -W` status success plus a positive `pidof -s` result; stop waits for package process absence. Commands have timeouts and `kill_on_drop`.
- Pause/resume return explicit `UnsupportedOperation`. A confirmed-running stop failure restores the prior Running/Paused state; an unknown outcome remains Stopping for reconciliation/retry.

**Authored, not executed:** regression cases for missing driver, launch failure/invalid PID, unsupported pause/resume, cancellation of start/stop waiters, and stop outcome mapping.

**Remaining:** PID evidence is package-process-wide, not proof of the exact activity/task. No runtime/Binder health gate is wired; real Binder IPC remains blocked on A1.0 and later approvals. Actual command timeout/pidof behavior has no process-injection runtime test. AppRegistry/runtime synchronization is not demonstrated end to end.

## APK inspection and installation — source implementation; Package Manager not run

**VERIFIED by source inspection:**

- The inspector extracts `AndroidManifest.xml` from the APK ZIP before parsing binary AXML. It parses package name, version name/code, min/target SDK, application label when directly encoded, requested permissions and native ABI directory entries.
- Classic ZIP structure, local/central entry consistency, declared sizes, CRC, raw DEFLATE output and input bounds are checked. APK input is capped at 512 MiB; manifest expansion at 16 MiB; aggregate expanded content at 2 GiB. ZIP64, encryption, unsupported ABI libraries and split APK/APKS inputs are rejected.
- CLI reads are bounded and JSON includes parsed metadata. APK package metadata no longer synthesizes version/SDK/permission defaults. Unknown fields use optional values; requested permissions remain distinct from granted permissions.
- Installer requires the approval set to exactly match requested permissions, checks native ABI compatibility against the configured Android runtime, stages to a generated path, verifies staged SHA-256, checks `pm install` exit status and exact installed package identity, and confirms absence after uninstall.

**Authored, not executed:** raw-DEFLATE, multi-entry archive, malformed/truncated ZIP, CRC mismatch, invalid AXML, metadata extraction, split rejection, size-bound CLI, package-list exact identity/query status, permission review and pending-writer timeout tests.

**Remaining:** no PM fake/backend seam tests the install/update/uninstall command behavior. PM confirmation checks package existence, but metadata is populated from the APK and installed version/signature/SDK/permissions are not compared. If `pm install -r` replaces an app and later verification fails, the method has no rollback/partial-update result. No production Package Manager caller or AppRegistry/Launcher publication path was found. No running runtime exists here to verify ABI or install behavior. SDK compatibility against `ro.build.version.sdk` is not implemented. Launcher activity parsing is not implemented.

`PackageInfo` changed so version code, SDK and permissions can be unknown (`Option`); an Android-specific metadata structure carries parser-derived values. AUR and Flatpak constructors use `None` for Android-only metadata. This is an API/serialization shape change and needs downstream compatibility review.

## Graphics and LEOS windows — bounded source validation; Android rendering blocked

**VERIFIED by source inspection:**

- Existing listener implements Unix `SOCK_SEQPACKET`, default owner-only socket mode, peer UID/GID verification, bounded queueing, malformed message/FD rejection, idle/disconnect handling and explicit shutdown/join. DMA-BUF FDs transfer as owned descriptors to the service; Wayland surface code explicitly tears down buffers/surfaces.
- F.7 tightens descriptor validation: nonzero surface ID, Wayland signed-dimension bounds, checked linear row-byte multiplication, exact 48-byte header; listener config rejects zero idle timeout and world-accessible socket modes.

**Authored, not executed:** descriptor ID/overflow/trailing-byte/row-size tests and listener configuration validation tests.

**Remaining:** no production lifecycle owner starts/stops the listener; no Android-side buffer producer or SurfaceFlinger/BufferQueue exporter is present; current runtime `present_android_buffer` is a callable handoff only. Wayland presentation does not establish an xdg app window or the intended Hyprland association; window bridge event matching remains a placeholder. Fence semantics and Android buffer reuse contract are not proven. There is no real Android frame, resize, minimize/resume, or close/relaunch test. Graphics PASS is therefore **NOT VERIFIED**.

## Independent review

An independent read-only review was performed for lifecycle and APK changes. It identified cancellation/stop truthfulness, public state mutation, the APK CLI unbounded read, archive counting, write cancellation, and cleanup issues; fixes were incorporated. Review did not execute tests or runtime operations. The remaining limitations above are not waived by review.

## Verification evidence

| Check | Command/result |
|---|---|
| Formatter | Existing stable Windows toolchain `rustfmt 1.10.0-stable --check --edition 2024` on changed Rust files: **PASS, exit 0** |
| Whitespace check | Targeted `git diff --check` on changed source files: **PASS, exit 0** |
| APK inspector tests | `cargo test --offline --locked -p mark-apk-inspector`: **BLOCKED before compilation, exit 1** — lock requires `ipnet 2.12.3`, offline index/cache has at most `2.12.2` |
| Package manager tests | `cargo test --offline --locked -p mai-package-manager`: **BLOCKED before compilation, exit 1** — same dependency-resolution failure |
| Lifecycle tests | `cargo test --offline --locked -p mai-core`: **BLOCKED before compilation, exit 1** — same dependency-resolution failure |
| Graphics tests | `cargo test --offline -p mai-graphics-bridge`: **BLOCKED before compilation, exit 1** — same dependency-resolution failure |
| Runtime/GUI acceptance | **NOT RUN** — no Android runtime, producer, or authorized LXC/Binder environment was started |

Tests described in source are not test PASS results. No Cargo test reached compilation.

One invocation through the Rustup proxy began synchronizing the repository-pinned Rust 1.89 toolchain and downloading components. It was interrupted as soon as the automatic sync was observed. No test/build followed that invocation, and no cleanup or toolchain repair was performed.

## Authorization and next decision

- **A1.0 remains NOT APPROVED.** No Option A adoption is inferred.
- No VM, WSL, LXC, BinderFS, kernel, ISO, AOSP, package-system, security-policy, disk, EFI or partition operation was performed.
- F.8 and M4.18.10 have not started.
- Before calling F.7 complete, provide a usable authorized build environment and resolve the offline dependency lock/cache mismatch; add an injectable PM command backend and version/update outcome checks; connect the registry only after verified PM success; and decide whether/when to authorize an Android graphics runtime/producer investigation. Do not use a mock backend or placeholder window as runtime acceptance evidence.

## Multi-agent handoff review — 2026-12-09

**No implementation files were changed in this handoff review.** The implementation owner, independent auditor and selective researcher completed separate scopes. A1.0 remains **NOT APPROVED**.

### Subsystem status

| Area | Status | Handoff result |
|---|---|---|
| Lifecycle | **PARTIAL** | Existing F.7 fixes and authored tests cover missing driver, failure, cancellation and stop outcomes. Tests were not run. PID evidence remains package-wide rather than exact activity/task evidence. |
| APK Inspector | **PARTIAL** | Existing parser and authored tests are source-reviewed. Tests were not run; full supported-APK compatibility and all AXML/ZIP edge cases are not established. |
| Package Manager | **PARTIAL / BLOCKED** | Install verifies command success and package presence only. It does not compare installed version/signature/SDK/permissions; update rollback/partial outcome is absent. No PM fake backend or live PM operation was used. |
| Registry | **BLOCKED** | No production `ApkInstaller` → `AppRegistry`/Launcher call path was found. Registry registration remains separate from Package Manager installation. |
| Graphics | **BLOCKED** | No Android producer/exporter, production listener owner, fence/buffer reuse contract or xdg-toplevel/window association is integrated. No real frame was displayed. |
| Cargo recovery | **BLOCKED** | H:-only inspection found no Cargo config, registry source or index in the checked H locations for locked `ipnet 2.12.3`. Prebuilt `target/debug/deps` artifacts exist but do not prove package source/version resolution. |
| Regression tests | **NOT RUN** | Previous F.7 Cargo attempts stopped at offline dependency resolution before compilation. |

### Cargo dependency investigation

- `android/Cargo.lock` pins `ipnet 2.12.3`; `android/mai-android-platform/Cargo.toml` requires `ipnet = "2"`.
- Read-only H: inspection covered the relevant manifests/lockfile, repository and Android `.cargo` locations, and expected H-root cache locations (`H:\.cargo`, `H:\Cargo`, `H:\rustup`). No source/index cache for `2.12.3` was found there. Existing compiled `ipnet` `.rmeta`/`.rlib` artifacts cannot substitute for Cargo registry source and index metadata.
- The prior F.7 offline Cargo transcript reported candidates only through `2.12.2`; this handoff did not access C: to re-check that cache. Workspace resolution includes `mai-android-platform`, but the prior failure cannot be attributed solely to workspace membership without reproducing Cargo's resolver trace.
- **PROPOSED, not executed:** after separate approval, populate an isolated `CARGO_HOME` on H: (for example `H:\LinuxOSbykrlmrk\.codex-cargo-home`) from an approved trusted artifact source or internal mirror with the exact locked crate plus matching registry/index metadata, then run the pinned Cargo commands offline with `CARGO_HOME` directed there. Do not use compiled `target` artifacts as a source cache. No dependency was downloaded in this handoff.

### Independent review findings

- **Medium:** post-install query checks exact package presence, but displayed version/SDK/permissions and signatures remain APK-derived or unknown. A replacement can occur before a later query fails; there is no rollback or explicit partial-update outcome.
- **Medium:** APK min/target SDK is not compared to `ro.build.version.sdk` in the target runtime.
- **High for end-to-end readiness:** no production Package Manager install-to-registry/launcher path was found; registry entries remain disconnected from install outcomes.
- **High for graphics readiness:** the listener has no production owner and there is no Android-side producer/SurfaceFlinger exporter or verified surface-to-window presentation.
- **Medium:** `am start -W` plus `pidof -s <package>` confirms request acknowledgment and a package process, not the requested activity/task specifically.
- Lifecycle review found no additional defect in the current state-privacy, cancellation-finalization, failed-launch, stop-outcome, or unsupported pause/resume paths.

No changes were made in response to these findings because PM/registry orchestration and installed-version rollback need a concrete API/backend decision, while graphics requires a proven producer/export path and runtime authorization.

### Graphics dependency research

The Android NDK describes `AHardwareBuffer` as an opaque shareable buffer with explicit acquire/release lifetime, but does not document a generic public AHardwareBuffer-to-DMA-BUF-FD export API. A platform/vendor-supported export path must be demonstrated; an opaque handle must not be assumed to be a DMA-BUF. [Android NDK AHardwareBuffer](https://developer.android.com/ndk/reference/group/a-hardware-buffer)

The Wayland linux-dmabuf protocol requires per-plane FD/index/offset/stride and DRM format/modifier compatibility; FD transfer alone does not establish buffer synchronization. Kernel DMA-BUF documentation describes implicit/explicit fences and CPU access synchronization. A desktop window also needs an xdg-shell role (`xdg_toplevel`) and configure/ack/commit lifecycle; a plain `wl_surface` is not by itself a mapped top-level window. [linux-dmabuf protocol](https://wayland.app/protocols/linux-dmabuf-v1), [DMA-BUF kernel documentation](https://docs.kernel.org/6.16/driver-api/dma-buf.html), [Wayland core](https://wayland.app/protocols/wayland), [xdg-shell protocol](https://wayland.app/protocols/xdg-shell)

Proposed dependency path: Android renderer/producer → platform-supported FD export and native-fence contract → authenticated SCM_RIGHTS metadata transport → receiver validation/FD lifetime → compositor-advertised linux-dmabuf import → xdg-toplevel role/configure/commit → release/fence-aware producer reuse. If producer and consumer are on different kernels/devices, direct DMA-BUF FD sharing may not be available; that transport choice remains **NOT VERIFIED**. This is research/design guidance, not implementation or runtime evidence.

