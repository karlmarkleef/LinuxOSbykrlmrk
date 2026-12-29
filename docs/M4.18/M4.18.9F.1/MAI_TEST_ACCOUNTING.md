# M4.18.9F.1 — MAI test accounting

Command used (WSL distro `MarkLinuxBuildTools`):

```
cd /mnt/h/LinuxOSbykrlmrk/android
cargo test --workspace --exclude mai-security-manager --no-fail-fast
```

Result: exit code 0 (all suites passed). Note: `mai-security-manager` was
excluded because its tests cannot link in this environment (missing native
`libseccomp`).

Per-crate breakdown (unittests + integration tests + bin):

| Crate | Unit tests | Integration tests | Bin tests | Total passed | Failed | Ignored | Exit |
|-------|-------------|-------------------|-----------|---------------|--------|---------|------|
| mai_android_platform | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| mai_android_runtime | 11 | 0 | 0 | 11 | 0 | 0 | 0 |
| mai_audio_bridge | 15 | 5 | 0 | 20 | 0 | 0 | 0 |
| mai_clipboard_bridge | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| mai_core | 21 | 0 | 0 | 21 | 0 | 0 | 0 |
| mai_graphics_bridge | 63 | 5 | 0 | 68 | 0 | 0 | 0 |
| mai_input_bridge | 19 | 5 | 0 | 24 | 0 | 0 | 0 |
| mai_notification_bridge | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| mai_package_manager | 10 | 0 | 0 | 10 | 0 | 0 | 0 |
| mai_window_bridge | 7 | 0 | 0 | 7 | 0 | 0 | 0 |
| mark_apk_inspector | 9 | 0 | 0 | 9 | 0 | 0 | 0 |
| mark_apk_inspect (bin) | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| **Total** | **155** | **15** | **0** | **170** | **0** | **0** | **0** |

Correction: sum of per-crate totals = 0+11+20+0+21+68+24+0+10+7+9 = 170.
Doc-tests: 0 for every crate (13 crates).

Other checks (same workspace):

- `cargo check --workspace` → exit 0 (PASS).
- `cargo fmt --all -- --check` → exit 0 (PASS, after formatting the crates
  touched in M4.18.9F.1: `mai-input-bridge`, `mai-security-manager`).

Blocked suites:

- `mai-security-manager` (`cargo test -p mai-security-manager`): link
  fails with `/usr/bin/ld: cannot find -lseccomp`. Not run; requires
  `libseccomp-dev` installation (separate authorization).

Device-dependent tests (host-dependent, may skip in a given environment):

- `mai_input_bridge` `uinput_integration` (5 tests): 5 passed in this
  environment (with `/dev/uinput` present, tests running as root). Note that
  `write_input_event_through_uinput` is opt-in via
  `MAI_INPUT_TEST_UINPUT_WRITE=1` and does not inject host input unless set.
- `mai_audio_bridge` `audio_integration` (5 tests) and
  `mai_graphics_bridge` `drm_gbm_test` (5 tests): 5 passed each.
