# F.13 Authorization Boundary Audit

Milestone: M4.18.9F.13 (residual findings F-6..F-9; Task A)
Baseline HEAD: `9718e29918c74126348dea7b0d939dce3a088e07` (branch `main`, unchanged)
Status: **SOURCE AUDIT PASS; RUNTIME NOT VERIFIED; INDEPENDENT AUDIT NOT RUN**

This report enumerates the package-manager and registry public surface that can
affect APK install, update, removal, metadata, state, or registry files, and
states how the APK capability boundary is protected. It is a source-level audit
of the code in this worktree, not a runtime verification.

---

## 1. APK capability boundary (enforced)

| Surface | Visibility | Can it install/remove APK bytes? | Evidence |
|---|---|---|---|
| `ApkInstaller::install_apk` | `pub(crate)` | Yes, but only inside the crate | `mai-package-manager/src/apk_installer.rs:123` |
| `ApkInstaller::install_apk_after_permission_review` | `pub(crate)` | Yes, crate only | `apk_installer.rs:131` |
| `ApkInstaller::install_apk_after_permission_review_checked` | `pub(crate)` | Yes, crate only; re-hashes the file and compares to the inspected digest | `apk_installer.rs:148-160` |
| `ApkInstaller::update_package` / `update_package_after_permission_review` | `pub(crate)` | Yes, crate only | `apk_installer.rs:531`, `:540` |
| `ApkInstaller::remove_package` | `pub(crate)` | Yes (removal), crate only | `apk_installer.rs:418` |
| `ApkInstaller::new`, `with_container_name`, `has_container` | `pub` | No (construction/introspection only) | `apk_installer.rs:85-101` |
| `ApkInstaller::list_installed_packages`, `is_package_installed`, `installed_version_code`, `validate_apk` | `pub` | No (read-only inspection; `validate_apk` does not install) | `apk_installer.rs:453-555` |
| `PackageBackend::install` / `uninstall` | `pub` trait, token parameter | Only with a `TransactionAuthorization` | `transaction.rs:222-255` |
| `PackageTransactionManager::install` / `update` / `uninstall` | `pub` | Yes, orchestrated; policy gate, journal, token mint | `transaction.rs:536`, `:613`, `:729` |
| `PackageManager::install` / `remove` / `upgrade` / `verify` | `pub` | No: explicit fail-closed errors; directs callers to the transaction manager | `lib.rs:171-191`, `:226-254` |
| `FlatpakBackend` / `AurBackend` install/remove/update | `pub` | Separate package ecosystems, not the Android APK path | `flatpak_backend.rs`, `aur_backend.rs` |

External crates cannot call the low-level APK entry points: three
`compile_fail` doctests on `ApkInstaller` prove that
`install_apk`, `update_package`, and `remove_package` are not reachable
from outside `mai-package-manager` (`apk_installer.rs:43-69`). These run as
doctests and are part of the regression evidence.

## 2. Transaction capability token

`TransactionAuthorization` (`transaction.rs:170-214`) is bound to four values:

- `operation`: `Install`, `Update`, or `Uninstall`;
- `package_name`: the inspected package the token was minted for;
- `expected_sha256`: the inspected APK digest (None for uninstall);
- `transaction_id`: journal correlation.

Properties:

- Fields are private. There is no `Clone`, `Serialize`, `Deserialize`, or
  `Default` implementation, so a token cannot be cloned or round-tripped.
- The constructor and all accessors are `pub(crate)`
  (`transaction.rs:179-213`). Two `compile_fail` doctests prove that
  downstream code cannot use the tuple/struct constructor or the fields
  (`transaction.rs:152-168`).
- The production backend (`ApkInstaller`) re-checks the token at the boundary:
  - operation must be `Install`/`Update` for install (`transaction.rs:303-310`);
  - `expected_sha256` must equal the inspected digest (`:311-315`);
  - after install, the installed package id must equal the token package
    (`:330-336`);
  - uninstall requires `Uninstall` and the exact package id
    (`:345-355`).
- The checked install path re-hashes the APK immediately before invoking the
  package manager and rejects a changed file (`apk_installer.rs:152-160`), so a
  token minted for inspected bytes cannot install different bytes.
- A third-party `PackageBackend` implementation could ignore the token, but the
  production backend does not; the token is a capability contract for in-crate
  callers and a defense-in-depth check for the real installer. This is
  documented at `transaction.rs:299-302`.

Regression tests:

- `production_backend_rejects_install_token_for_another_digest`
  (`transaction.rs:2789`).
- `production_backend_rejects_token_for_a_different_uninstall_package`
  (`transaction.rs:2829`).
- `production_backend_accepts_matching_uninstall_token_then_fails_closed_without_container`
  (production backend accepts a correctly bound token and then fails closed
  because no container is configured).
- Compile-fail doctests for the token constructor, `VerifiedSignature`, and
  `remove_package`.

## 3. How `remove_package` is protected

1. `ApkInstaller::remove_package` is `pub(crate)` (`apk_installer.rs:418`).
2. Its only production caller is the `PackageBackend::uninstall` implementation
   (`transaction.rs:340-357`), which validates the uninstall token first.
3. `PackageTransactionManager::uninstall` (`transaction.rs:729`) mints the
   token only after checking the registry entry, package-manager state, and
   journal preconditions; it records a journal entry before the removal.
4. External crates get a compile error; a `compile_fail` doctest locks this in
   (`apk_installer.rs:63-69`).
5. Removal still re-checks the package is actually gone after the backend call
   and restores/updates the registry based on the observed state
   (`transaction.rs:767-845`).

## 4. Registry public mutation surface

`AppRegistry` keeps its public metadata/state API:

`register`, `register_new`, `update_install_state`, `record_launch`,
`set_runtime_available`, `update_runtime_info`, `update_metadata`,
`update_config`, `sync_from_runtime`, `mark_installed`, `mark_install_failed`,
`mark_installing`, `mark_updating`, `mark_uninstalling`,
`commit_fresh_install`, `commit_verified_install`, `restore_snapshot`,
`unregister`, `reload` (`app_registry.rs:849-1466`; exact list in section 6).

These APIs mutate the registry cache and persisted metadata. They **cannot
install or remove APK bytes**; only the package manager can, and the package
manager is the source of truth (`transaction.rs` recovery and install paths).
The transaction coordinator uses the registry primitives after package-manager
confirmation.

Residual finding **A-1 (Low, accepted for F.13):** any in-process caller with an
`AppRegistry` handle can call `mark_installed` or `commit_fresh_install` and make
the registry claim an install that the package manager did not perform. This is
a metadata-integrity gap, not an APK authorization bypass. Reconciliation
(`PackageTransactionManager::verify`/`reconcile`) detects registry/PM
divergence, and boot recovery repairs journaled transactions. Restricting the
registry API would require a capability redesign across several crates and was
not attempted in F.13.

Residual finding **A-2 (Info):** the crate boundary is the trust boundary. A
malicious module inside `mai-package-manager` can mint a token with the
`pub(crate)` constructor. Rust's visibility model cannot defend against code
compiled into the same crate; the boundary protects downstream crates and the
production backend validates what it receives.

## 5. Public API inventory (Task A)

### 5.1 mai-package-manager

- `transaction.rs`: `PackageTransactionManager::new`, `journal_dir`, `install`,
  `update`, `uninstall`, `verify`, `reconcile`, `recover` (public);
  `TransactionPolicy` fields; `TransactionAuthorization` (opaque public type);
  `PackageBackend` (public trait); `JournalEntry`, `RecoveryReport`,
  `UninstallOutcome`, `VerificationOutcome`, `Reconciliation` (public data).
- `apk_installer.rs`: public read/introspection APIs listed in section 1;
  install/update/remove are `pub(crate)`.
- `lib.rs` (`PackageManager`): `initialize`, `install` (fail-closed), `remove`
  (fail-closed), `search`, `show`, `list_installed`, `update_database`,
  `upgrade`, `clean_cache`, `verify` (fail-closed), `get_package_info`.
- `flatpak_backend.rs`, `aur_backend.rs`: separate ecosystems; not APK.

### 5.2 mai-core `AppRegistry`

Reads: `get`, `get_by_package`, `list`, `list_installed`, `list_launchable`,
`query`, `stats`, `validate`. Mutations: `register`, `register_new`,
`update_install_state`, `record_launch`, `set_runtime_available`,
`update_runtime_info`, `update_metadata`, `update_config`, `sync_from_runtime`,
`mark_installed`, `mark_install_failed`, `mark_installing`, `mark_updating`,
`mark_uninstalling`, `commit_fresh_install`, `commit_verified_install`,
`restore_snapshot`, `unregister`, `reload`, `new`, `new_default`
(`app_registry.rs:453-1466`).

Every mutation and read now goes through `begin_mutation`/`ensure_synced` so the
persist lock and cross-process file lock are honored. `register`,
`commit_fresh_install`, `commit_verified_install`, `mark_installed`,
`restore_snapshot`, and `unregister` remain public; see finding A-1.

### 5.3 Lifecycle / state

`MaiRuntime::get_app`, `list_apps`, `start_app`, `stop_app`, `pause_app`,
`resume_app`, `handle_command` (private). The lifecycle driver trait is public;
the state machine only transitions `Running` after a positive live PID check
(Section 5 of `LIFECYCLE_CRASH_RECOVERY.md`).

## 6. Verdict

| Area | Verdict | Basis |
|---|---|---|
| External APK install/update bypass | **PASS (source)** | `pub(crate)` + compile-fail doctests + token checks |
| External APK removal bypass | **PASS (source)** | `remove_package` `pub(crate)` + compile-fail doctest + token gate |
| Token forgery from downstream crate | **PASS (source)** | private fields, no public constructor, compile-fail tests |
| Token clone/replay across packages | **PASS (source)** | no `Clone`, package/digest/operation binding, regression tests |
| Registry metadata authorization | **ACCEPTED RESIDUAL A-1 (Low)** | public cache primitives; no APK capability |
| Third-party backend ignoring token | **ACCEPTED RESIDUAL A-2 (Info)** | production backend enforces; crate-internal trust |
| Runtime behavior | **NOT RUNTIME VERIFIED** | no Android container / Binder / ART runtime |

No source-level authorization bypass was found on the Android APK path.
Independent audit of this report was not run (see `INDEPENDENT_AUDIT.md`).
