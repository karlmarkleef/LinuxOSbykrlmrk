# M4.18.9F.8 — Dependency Recovery, Integration Closure & Graphics Feasibility

**Updated:** 2026-12-09
**Result:** **PARTIAL — bounded source fixes reviewed; Cargo resolution blocked; tests not run; graphics feasibility documented, runtime not authorized or verified.**
**Approval:** A1.0 remains **NOT APPROVED**.

## Baseline and protected scope

- Repository: `H:/LinuxOSbykrlmrk`; branch `main`; HEAD `9718e29918c74126348dea7b0d939dce3a088e07`.
- The worktree was already extensively dirty before F.8, including Android sources, historical reports, VM-related files, AOSP material, scripts, and other user changes. No reset, clean, stash, overwrite, commit, or push was performed.
- F.8 did not access `C:\Users\Admin\.rustup`, invoke Cargo/Rustup, download dependencies, or perform build/runtime/infrastructure/disk operations. The only C:-path read was the user-supplied F.8 task attachment; no C: project, toolchain, cache, or build artifact was accessed.
- No F.7 report was rewritten. F.8 status is recorded separately.

## Task A — Cargo dependency recovery

**BLOCKED; recovery is not claimed.**

- Read-only inspection confirmed `android/Cargo.lock` pins `ipnet 2.12.3`, while `android/mai-android-platform/Cargo.toml` requests `ipnet = "2"`.
- Checked H: locations had no usable Cargo registry source/index for the locked package: repository and Android `.cargo`, `H:\.cargo`, `H:\Cargo`, and `H:\rustup`. Android `target/debug/deps` contains compiled `ipnet` artifacts, which do not provide Cargo's source and index metadata and do not prove locked offline resolution.
- The previous F.7 offline Cargo attempt reported cached candidates only through `2.12.2`. This task did not invoke Cargo to reproduce the failure, did not inspect C: caches, and did not trigger a Rustup proxy.
- To restore offline resolution, an authorized trusted source must provide the exact locked `ipnet 2.12.3` crate and matching registry/index metadata in an isolated Cargo home on H:. Any download/install requires the user's prior approval after stating the exact artifact, version, size, destination, and command. No download is proposed or performed here.

## Task B — Source integration

**PARTIAL.** The implementation owner made bounded edits; an independent read-only reviewer checked the exact changes and found no correctness regression.

- `AppLifecycleManager::create_app` and `MaiRuntime::register_app` now perform duplicate detection and insertion under one map write lock using an entry operation. Concurrent duplicate registration returns an error and preserves the winning handle.
- Concurrent duplicate-registration regression tests were authored for both managers. They were not executed.
- APK install preflight now queries `ro.build.version.sdk` with a timeout when the APK has a known `minSdk`; it fails closed on command/query/parse failure and rejects a known minimum greater than the runtime API. Unknown APK minSdk remains unknown and is left to Package Manager. A parser test was authored; no fake-backend test verifies the whole install-preflight path.
- `targetSdk` remains parsed/reported metadata and is not compared as a runtime compatibility ceiling.
- Independent review confirms remaining gaps: signature verification is not implemented (`verify_signatures` is unused and installed signature fields are absent); a successful `pm install -r` followed by query failure can leave a changed package without rollback/partial-result reporting; update does not compare installed version/signature against the APK; and uninstall has no registry integration.
- No production Package Manager install/uninstall-to-AppRegistry/Launcher path was found. Registry state and Package Manager outcomes remain separate. Transactional integration and update rollback are not implemented because no proven backup/restore API or explicit registry compensation design exists.
- Split APK support remains unsupported.

## Task C — Regression verification

**NOT RUN; dependency resolution was unavailable and no Cargo command was attempted in F.8.**

- Relevant tests identified (all **not run**):
  - `mai-core`: new `concurrent_create_app_rejects_duplicate_without_overwriting` and `concurrent_register_app_rejects_duplicate_without_overwriting`; lifecycle cases include `start_without_driver_fails_without_state_change`, launch/stop/cancellation tests; registry unit tests include `test_register_and_get`, `test_duplicate_package_rejected`, and `test_install_state_transitions`. There is no installer-to-registry integration test.
  - APK Inspector: `test_split_apk_archive_is_rejected`, `test_negative_sdk_value_is_rejected`, and existing manifest/ABI parsing tests.
  - Package Manager: new `runtime_sdk_property_requires_a_positive_numeric_api_level`; existing `package_query_requires_success_and_exact_identity`, package validation and staging timeout cases. No fake backend test verifies minSdk preflight prevents install.
  - Graphics: descriptor tests `descriptor_roundtrip_is_lossless`, `descriptor_rejects_zero_surface_id_and_wayland_dimension_overflow`, and backend `test_validate_dmabuf_params_*` validation cases.
- No test compiled or executed. No test PASS is claimed.
- `git diff --check` was run by the implementation owner and reported no whitespace errors; Git emitted only LF-to-CRLF working-copy warnings. This is a whitespace check, not a build or test.

## Task D — Graphics feasibility

**BLOCKED for real application presentation; source and architecture only. No Android frame or Hyprland window was runtime-verified.**

- **Existing host source:** Android DMA-BUF listener uses `SOCK_SEQPACKET`/`SCM_RIGHTS`, descriptor validation, and a bounded dispatch queue. The graphics bridge can import a received FD through `zwp_linux_dmabuf_v1`, attach to a `wl_surface`, commit, and observe `wl_buffer.release`.
- **Existing Android source:** `AgentOwnedBufferSource` allocates its own AHardwareBuffer; `ImageReaderBufferSource` acquires ImageReader frames and exposes an ANativeWindow. The agent lifecycle does not pass that window to an Android app or renderer. This is not evidence of arbitrary app-frame capture or presentation.
- **Wire/ownership gaps:** MAI v1 sends one FD and basic geometry/format metadata, without an explicit fence FD, plane count, or per-plane offsets. Sender release is not coupled to compositor release feedback. Safe reuse of ImageReader frames while the compositor reads them is not established. Host submission currently adds plane 0 only; multi-plane import is not demonstrated.
- **Wayland/window gaps:** the inspected presenter creates a `wl_surface` and commits buffers but does not create an `xdg_surface`/`xdg_toplevel` or complete initial configure/ack. The separate foreign-surface and SurfaceControl managers are stubs.
- **Required dependency closure:** app-connected producer → platform-supported buffer export and ownership contract → complete plane/format/modifier metadata → synchronization/fence and producer reuse feedback → authenticated FD transfer → negotiated compositor import → xdg-toplevel configure/commit plus resize/close lifecycle. Cross-kernel/device FD sharing remains unverified.
- The Android NDK does not establish a generic portable AHardwareBuffer-to-DMA-BUF-FD export contract. Platform/vendor support must be proven before treating an opaque handle as an exportable DMA-BUF.

References: [Android NDK AHardwareBuffer](https://developer.android.com/ndk/reference/group/a-hardware-buffer), [Wayland linux-dmabuf](https://wayland.app/protocols/linux-dmabuf-v1), [Wayland xdg-shell](https://wayland.app/protocols/xdg-shell), [Linux DMA-BUF synchronization](https://docs.kernel.org/driver-api/dma-buf.html).

## Independent audit reconciliation

- **Resolved in source, tests authored but not run:** duplicate registration overwrite race; known-minSdk preflight.
- **No regression found in those exact patches.**
- **Remaining:** no end-to-end fake-command test for minSdk preflight; PM signature/version validation and rollback; PM-to-registry/launcher integration; no genuine app-frame producer/export/sync/xdg-toplevel chain.
- Audit was read-only and ran no Cargo/Rustup/download/runtime operation.

## Exact commands and outcomes recorded in this task

- `git rev-parse HEAD` → `9718e29918c74126348dea7b0d939dce3a088e07`.
- `git branch --show-current` → `main`.
- `git status --short` → extensive pre-existing dirty/untracked state; preserved.
- Read-only PowerShell listings of checked H: Cargo locations and `android/target/debug/deps/*ipnet*` → no H-local source/index cache found; compiled artifacts present.
- `git diff --check` (implementation owner) → no whitespace errors; LF-to-CRLF warnings only.
- Cargo resolution, tests, build, Clippy, Rustfmt, and runtime checks → **not run**.

## Gate and next milestone

A1.0 remains **NOT APPROVED**. F.8 does not authorize F.9, runtime deployment, LXC/BinderFS, WSL/VM, AOSP/kernel/ISO/EFI, or disk work.

Next: obtain explicit approval for a named H:-resident dependency artifact/source and offline-resolution attempt; then run permitted Rust checks. In parallel, define a concrete transactional PM/registry API and prove the Android graphics producer/export/fence contract before implementation.
