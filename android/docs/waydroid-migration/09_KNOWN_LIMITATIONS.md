# Known Limitations

## Runtime Limitations

| Limitation | Description | Impact |
|------------|-------------|--------|
| No Waydroid runtime on host | Waydroid not installed; cannot test real integration | Cannot verify end-to-end APK installation |
| No GPU acceleration test | No physical/VM GPU test environment | Cannot claim graphics works |
| No container security test | No security audit performed | Cannot claim container isolation level |
| No suspend/resume test | Not implemented | Power management not verified |
| No multi-monitor test | Not implemented | Multi-monitor support unverified |

## Waydroid-Specific Limitations

| Limitation | Description | Workaround |
|------------|-------------|------------|
| Waydroid 1.6.x required | Minimum version 1.4.0; recommended 1.6.3 | Document version requirement |
| No split APK support | Waydroid CLI doesn't support `install-multiple` | Single APK only |
| No `.xapk` support | Not a standard Android format | Not applicable |
| ARM32 not supported | Waydroid has no 32-bit image | Document as unsupported |
| ARM64 translation | Requires libndk_translation (not integrated) | x86_64 native only |
| NVIDIA GPU limitations | Proprietary driver: no GBM; need EGLStreams | VirGL fallback; document limitation |

## MAI-Specific Limitations

| Limitation | Description | Status |
|------------|-------------|--------|
| No Waydroid CLI verification | `waydroid` command output parsing not verified against real CLI | Parsing logic is best-effort |
| No DBus integration | Waydroid DBus API not investigated | CLI-only adapter |
| No native bridge | libndk_translation not built/packaged | ARM64 apps may not run on x86_64 |
| No image update | Waydroid image updates handled separately | Document as out-of-scope |
| No backup/restore | Waydroid image snapshots separate from MAI | mark-backup/recovery crates exist but not integrated |

## What Is NOT Claimed

| Claim | Status | Reason |
|-------|--------|--------|
| Android runtime works | NOT VERIFIED | No Waydroid runtime test |
| GPU acceleration works | NOT VERIFIED | No physical/VM test |
| Container isolation = VM | FALSE | LXC shares kernel |
| All Android apps run | FALSE | ARM32 unsupported; ARM64 needs translation |
| Split APKs supported | FALSE | Waydroid CLI limitation |
| APK installation verified end-to-end | NOT VERIFIED | Requires Waydroid on host |
