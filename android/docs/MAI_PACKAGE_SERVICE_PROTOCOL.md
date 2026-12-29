# MAI Package Service Protocol

`mai-package-service` is a per-user Linux executable. Run `mai-package-service
serve` to initialize the MAI composition root, recover durable transactions,
synchronize the local registry from Android Package Manager, and listen at
`$XDG_RUNTIME_DIR/mai/package-service.sock` (or the absolute path in
`MAI_SOCKET_PATH`, honored by both server and client).

## Startup, readiness, and isolation

- **Single-instance lock**: `serve` acquires an exclusive non-blocking lock on
  `<socket-dir>/package-service.lock` (mode `0600`, symlinks rejected) before
  starting Waydroid or touching transaction journals.
- **Init-before-bind readiness**: `MaiPackageService::initialize` completes
  Waydroid startup, transaction recovery, and Android PM reconciliation *before*
  binding the Unix domain socket, so clients cannot race against partial startup.
- **Owner-only permissions**: On Unix, the state directory (`$XDG_STATE_HOME/mai`
  or `$HOME/.local/state/mai`), APK staging directory, and runtime socket
  directory are checked against symlinks and set to mode `0700`; the socket file
  and lock file are mode `0600`.
- **Peer credential verification (`SO_PEERCRED`)**: Every accepted socket
  connection is verified via `UnixStream::peer_cred()` against the service's
  effective UID (`geteuid`). Mismatched or unverifiable peers are rejected with
  error code `unauthorized_peer`.
- **Stale-socket recovery**: Before binding, `serve` probes an existing socket
  path. An active listener is preserved and startup fails; only a stale socket
  (`ConnectionRefused`/`NotFound`) is unlinked; non-socket paths are never
  removed.
- **Graceful shutdown**: `serve` handles `SIGINT`, `SIGTERM`, and protocol
  `shutdown`, stops accepting new connections, drains in-flight client requests
  for up to 15 seconds, then calls `MaiPackageService::shutdown()`.

## Wire format (protocol v1)

Each Unix domain socket connection carries one newline-terminated UTF-8 JSON
request (max 64 KiB, 15 s line read timeout) and receives one newline-terminated
UTF-8 JSON response (max 4 MiB, 300 s client read timeout).

Request envelope:
- `protocol`: `1` (unsupported versions return `unsupported_protocol`)
- `request_id`: caller-generated, 1–128 printable ASCII characters (malformed
  IDs return `invalid_request`)
- `op`: snake_case operation tag plus operation parameters

Response envelope:
- `protocol`: `1`
- `request_id`: echoed from request (empty on framing/parse/auth errors)
- `ok`: boolean
- `data`: JSON value when `ok == true`
- `error`: `{"code": "...", "message": "..."}` when `ok == false`
  - Error codes: `unauthorized_peer`, `invalid_request`, `request_timeout`,
    `unsupported_protocol`, `response_too_large`, `operation_failed`

### Supported operations

| Operation (`op`) | CLI subcommand | Parameters / behavior |
|---|---|---|
| `status` | `status` | Returns current Waydroid `RuntimeStatus` (session + container state + health). |
| `diagnostics` | `diagnostics` | Returns `ServiceDiagnostics` (protocol version, paths, runtime status, registry counts, `desktop_bridges_integrated: false`, `permission_grants_owner: "android_package_manager"`). |
| `inspect` | `inspect APK` | Bounded APK/ZIP/manifest/v2-v3 signature inspection. On CLI, runs locally without starting Waydroid. |
| `install` | `install APK --expected-package PKG --expected-sha256 HEX [--expected-signer HEX] [--approve-permission PERM]...` | Enforces reviewed package ID, SHA-256, optional signer SHA-256, complete permission review, v2/v3 verified signature, SDK/ABI compatibility, private staging, and Android PM confirmation. |
| `update` | `update APK --expected-package PKG --expected-sha256 HEX [--expected-signer HEX] [--approve-permission PERM]...` | Same guarantees as `install`, plus strict fail-closed **update signing continuity** against the installed package's recorded signer SHA-256 and non-downgrade enforcement. |
| `uninstall` | `uninstall PKG` | Removes package via Waydroid and confirms absence in Android PM before reconciling registry. |
| `verify` | `verify PKG` | Compares MAI registry state against authoritative Android PM state. |
| `launch` | `launch PKG` | Queries Android PM for package presence and current `MAIN`/`LAUNCHER` activity, refreshes registry if needed, and requests launch (`completion_confirmed: false`). |
| `show_full_ui` | `show-full-ui` | Requests Waydroid's full Android launcher UI through the managed adapter (`completion_confirmed: false`). |
| `list_installed` | `list-installed` | Reconciles registry from Android PM and returns installed entries. |
| `reconcile` | `reconcile` | Synchronizes registry cache from authoritative Android PM state. |
| `shutdown` | `shutdown` | Initiates orderly drain and service shutdown. |

Example CLI invocations:

```sh
mai-package-service serve
mai-package-service status
mai-package-service diagnostics
mai-package-service inspect ./app.apk
mai-package-service install ./app.apk \
  --expected-package org.example.app \
  --expected-sha256 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef \
  --expected-signer fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 \
  --approve-permission android.permission.INTERNET
mai-package-service update ./app-v2.apk \
  --expected-package org.example.app \
  --expected-sha256 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef \
  --expected-signer fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210
mai-package-service show-full-ui
mai-package-service verify org.example.app
```

## Desktop integration and APK review flow

- **On-demand systemd user unit**: `mai-package-service.service` has no
  `WantedBy=` entry, uses `ConditionFileIsExecutable=/usr/local/bin/mai-package-service`,
  `KillSignal=SIGINT`, `KillMode=mixed`, and `Restart=no`. Missing Waydroid
  never blocks LEOS desktop boot.
- **APK MIME & double-click handling**: `/usr/share/mime/packages/mark-apk.xml`
  registers `application/vnd.android.package-archive` (`*.apk`, subclass of
  `application/zip` without over-broad ZIP magic); `mark-apk-installer.desktop`
  and `mimeapps.list` bind double-clicking `.apk` files to
  `/usr/local/bin/mark-apk-review-install %f`.
- **Desktop review helper (`mark-apk-review-install [--update] APK`)**:
  - Rejects `.apks`, `.xapk`, `.apkm`, and `.aab` bundles before invoking the
    service.
  - Runs local `mai-package-service inspect` first (no Waydroid startup needed).
  - Displays package identity, label, version/versionCode, min/target Android
    SDK, native ABIs and ARM translation notice, launcher activity, APK SHA-256,
    verified signer certificate SHA-256, signature status, and requested Android
    permissions in Zenity (`--no-markup`).
  - Explicitly states that current Android permission grants are **not queried
    by MAI** and that requested permissions are **not automatically granted** —
    Android Package Manager remains sole authority over grants.
  - Blocks unsigned, invalid, or unsupported signatures fail-closed before
    starting the service.
  - On user confirmation, starts the on-demand user unit if needed and sends
    `--expected-package`, `--expected-sha256`, `--expected-signer`, and every
    `--approve-permission` to `mai-package-service`.
- **Unified launcher routing**: `mark-android-launch` (default full-UI and all
  flags `--app`, `--install`, `--update`, `--list`, `--status`, `--diagnostics`)
  and `mark-compat-center` (Android tab) route exclusively through `mark-apk`
  and `mai-package-service`.

## Threat model and honest security boundaries

- **Cross-user protection**: Mode `0700` runtime/state/staging directories,
  mode `0600` socket/lock files, and `SO_PEERCRED` peer-UID verification block
  unprivileged processes running under *other* Linux UIDs.
- **Same-user threat model (explicit limitation)**: Because `mai-package-service`,
  `mark-apk-review-install`, and Zenity all run under the same desktop user UID,
  Unix socket permissions and `SO_PEERCRED` **cannot** prevent another arbitrary
  process running as the same UID from connecting directly to
  `package-service.sock` and supplying valid `reviewed_package_name`,
  `reviewed_sha256`, `reviewed_signer_sha256`, and `approved_permissions` fields
  without displaying a Zenity dialog.
- **What the review binding *does* enforce**:
  1. Prevents accidental TOCTOU file swaps between inspection/review and
     installation (package ID, exact SHA-256, signer SHA-256, and private
     staged copy).
  2. Guarantees unverified/tampered APKs, bundle formats, SDK/ABI mismatches,
     downgrades, and update signer changes fail closed inside the service
     regardless of which client sent the request.
  3. Never claims cryptographic proof of interactive UI display and never grants
     Android runtime permissions.
- **Why no privileged broker was added here**: Enforcing UI-origin attestation
  against same-UID processes would require a separate privileged UID or
  compositor-trusted attention channel (e.g., polkit/Wayland security-context
  broker), which would widen the privileged attack surface and is out of scope
  for the current per-user service architecture.
