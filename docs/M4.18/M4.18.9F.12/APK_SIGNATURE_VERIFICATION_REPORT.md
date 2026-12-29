# M4.18.9F.12 - APK Signature Verification Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Findings addressed

- F.10 H-2: public low-level `ApkInstaller` entry points could bypass the
  signature policy enforced by `PackageTransactionManager`.
- Supplementary F.12 audit F-1 (High): making the inherent methods
  `pub(crate)` was not sufficient, because the public `PackageBackend` trait
  was implemented for `ApkInstaller` and its `install` method was callable by
  any downstream crate.

Both are now closed at the source level. A real APK Signature Scheme v2/v3
verifier is still not available offline, so the verification capability itself
remains BLOCKED and fails closed.

## 2. Public API boundary

`android/mai-package-manager/src/apk_installer.rs`:

`pub(crate)` install/update entry points:

- `install_apk`
- `install_apk_after_permission_review`
- `install_apk_after_permission_review_checked`
- `update_package`
- `update_package_after_permission_review`

`android/mai-package-manager/src/transaction.rs`:

- `TransactionAuthorization` is a public, zero-sized capability token with a
  private field and a `pub(crate)` constructor. Only
  `PackageTransactionManager` can mint it.
- `PackageBackend::install` and `PackageBackend::uninstall` require
  `&TransactionAuthorization`. A downstream crate can implement the trait, but
  it cannot call the mutating methods (it cannot construct the token), and it
  cannot obtain a token from the manager.
- Every manager install/update/uninstall path mints the token internally
  after `TransactionPolicy` validation and journaling.

Public non-mutating operations remain available: `validate_apk`,
`list_installed_packages`, `is_package_installed`,
`installed_version_code`, and `inspect`.

## 3. Compile-fail boundary tests

`ApkInstaller` documentation has two `compile_fail` doctests that lock the
inherent `pub(crate)` boundary (`install_apk`, `update_package`).

`TransactionAuthorization` documentation has:

- one ordinary doctest proving the type path is publicly nameable;
- two `compile_fail` doctests proving external construction fails:
  - `TransactionAuthorization::new()` (crate-private constructor);
  - `TransactionAuthorization(())` (private tuple field).

`cargo test -p mai-package-manager --doc --locked --offline`: 5 doctests pass
(1 normal + 4 compile-fail), 0 failed. If any entry point or the token
constructor becomes public, the corresponding doctest fails.

## 4. Fail-closed verification

- Default `TransactionPolicy` rejects an unsupported verifier.
- `test install_fails_closed_when_signature_verification_is_unsupported`
  asserts:
  - `PackageManagerError::VerificationFailed`,
  - the backend package is **not** installed,
  - the registry contains no entry.
- `TransactionPolicy::allowing_unverified_signatures()` is an explicit,
  recorded opt-out; it never produces a fake `Verified` result.
- The high-level `PackageManager::install/remove` methods remain unimplemented
  and return explicit errors rather than fabricating success.

## 5. Remaining blockers and residuals

No offline APK Signature Scheme v2/v3 verifier backend exists:

- no offline crypto dependency path was approved or available for this
  milestone;
- the verifier cannot inspect the APK signing block, certificates, or digest
  algorithms.

Residual limitations recorded by the supplementary audit:

- F-9a: the manager trusts the backend-reported signature. This is acceptable
  for the in-repo `ApkInstaller`, which always reports `Unsupported`, but the
  gate's strength depends on the backend implementation.
- F-9b: public `ApkInstaller::remove_package` is an uninstall-only path that
  bypasses manager journaling/registry reconciliation. It cannot install or
  update an APK; no public install/update bypass remains.

Status:

- source-level install/update policy gate: **PASS** (token + `pub(crate)`);
- real signature verification: **BLOCKED** (capability absent);
- runtime APK install: **NOT RUNTIME VERIFIED**.

No fake `Verified` status is reported anywhere.

## 6. Reconciliation

| Requirement | Status | Evidence |
|---|---|---|
| No public low-level install/update bypass | PASS (source) | `pub(crate)` inherent methods + token-gated `PackageBackend` |
| No external construction of the authorization token | PASS (source) | private field, `pub(crate)` constructor, 2 compile-fail doctests |
| Policy gate on all public install/update | PASS (source) | only `PackageTransactionManager` can mint the token |
| Unsupported verifier fails closed | PASS (source) | fail-closed test: no backend install, no registry entry |
| No fabricated `Verified` | PASS (source) | explicit error paths; opt-out is recorded |
| Public uninstall bypass (`remove_package`) | OPEN (Info) | uninstall-only residual, documented |
| Real APK v2/v3 verification | BLOCKED | no offline verifier backend |
| Runtime install/launch/uninstall | NOT RUNTIME VERIFIED | no runtime session |
