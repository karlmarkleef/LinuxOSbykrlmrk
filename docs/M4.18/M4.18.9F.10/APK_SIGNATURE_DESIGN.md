# M4.18.9F.10 — APK Signature Design

Date: 2026-12-10
Scope: APK install path and signature policy in
`android/mai-package-manager/src/{transaction.rs,apk_installer.rs,types.rs}`
and the split-APK rejection in `android/apk-installer/src/apk.rs`.
Design analysis only: no backend is implemented in F.10.

## 1. Current signature state (evidence)

- `ApkInspection.signature` is always set to
  `SignatureVerification::Unsupported` in the `ApkInstaller` backend's
  `inspect` (transaction.rs:180-182). The comment says: "No verifier backend
  exists in this workspace. This is reported explicitly; it is not a
  successful verification."
- `SignatureVerification` enum (types.rs:111-126):
  - `Unsupported` — no verifier available;
  - `Invalid(String)` — verifier rejected;
  - `Verified { verifier }` — verifier accepted.
  `Default for SignatureVerification` is `Unsupported` (types.rs:128-132).
- The only constructions found in workspace source are `Unsupported`
  (transaction.rs:182, transaction.rs:1560) and the `Default` impl
  (types.rs:128-132). There is no code path that constructs
  `SignatureVerification::Verified`.
- High-level transaction policy fail-closed: `validate_inspection`
  (transaction.rs:998-1028) matches on the signature:
  - `Verified` → allowed;
  - `Unsupported` → rejected unless `policy.require_verified_signature` is
    false (explicit opt-out `TransactionPolicy::allowing_unverified_signatures`,
    transaction.rs:245-254; default `require_verified_signature: true`,
    transaction.rs:227-233);
  - `Invalid(reason)` → rejected.
- The transaction layer is therefore fail-closed by default: with the only
  available backend reporting `Unsupported`, no transaction install can pass
  signature policy. Signature verification capability is BLOCKED.

## 2. Bypass via the low-level installer API (finding)

The high-level `PackageTransactionManager` enforces the signature policy in
`validate_inspection` (transaction.rs:1009-1028), but the low-level
`ApkInstaller` public methods do not:

- `ApkInstaller::install_apk` (apk_installer.rs:92-95) delegates to
  `install_apk_after_permission_review(apk_path, &[])` (apk_installer.rs:100-109),
  which calls `install_apk_data` (apk_installer.rs:137+) without any signature
  check.
- `ApkInstaller::update_package` (apk_installer.rs:494-498) delegates to
  `install_apk`, same bypass.
- `install_apk_data` inspects the APK with `mark_apk_inspector::apk::inspect_apk`
  (apk_installer.rs:147) but never consults
  `ApkInspection.signature` / any signature result.
- `ApkInstaller::validate_apk` (apk_installer.rs:516-...) also performs no
  signature check.
- No workspace code constructs `ApkInspection` with a `Verified` signature
  (the only constructor path is the `ApkBackend for ApkInstaller` impl at
  transaction.rs:155-185, which hardcodes `Unsupported`).

Consequence: a caller that bypasses the transaction manager can install an
unsigned APK even though the default transaction policy refuses unverified
signatures. The policy is enforced at the transaction layer only, not at the
installer layer.

Recommended (F.11, design): make the low-level install entry points require a
policy/verifier result, or make them `pub(crate)` so the only public install
path is the journaled transaction path.

## 3. Digest verification and TOCTOU analysis

- Transaction backend `inspect` (transaction.rs:155-165) reads the APK file
  once, enforces the 512 MiB limit (transaction.rs:159-163), parses the APK
  with `mark_apk_inspector`, and computes the SHA-256 of the same bytes
  (transaction.rs:183).
- The transaction `install` backend method (transaction.rs:188-200) uses
  `install_apk_after_permission_review_checked` with the inspected digest as
  `expected_sha256`.
- `install_apk_after_permission_review_checked` (apk_installer.rs:117-135)
  reads the file once (line 124), hashes those bytes (line 125), compares with
  the inspected digest (lines 126-132), and passes the same `Vec<u8>` to
  `install_apk_data` (line 133). The digest check therefore protects the
  exact bytes that are staged and installed.
- Inside `install_apk_data`, the bytes are copied into the container at a
  unique path (apk_installer.rs:231-234), and the staged copy is re-verified
  with `sha256sum` in the container before `pm install` (apk_installer.rs:236-263).
- Residual window: between the container digest check (lines 237-263) and
  `pm install` (lines 266-270), another process with container access could
  replace the staged file. The container is the trust boundary for that
  window; the code does not re-check after `pm install`.

## 4. Container preflight and split APK rejection

- Every install path calls `require_container()` before reading the APK
  (apk_installer.rs:79-85; checked path calls it at line 123 before
  `read_apk_file` at line 124; permission-review path at line 105 before
  line 106).
- Split APK/APKS input is rejected:
  - `android/apk-installer/src/apk.rs:231-234`: names ending in `.apk`,
    `.apks`, or starting with `splits/` are rejected.
  - `android/apk-installer/src/apk.rs:283-286`: manifest with a split
    attribute is rejected.
  - Regression tests exist: `test_split_apk_archive_is_rejected`
    (apk.rs:1358-1367).

## 5. Architecture options for an APK signature verifier (design only)

APK signature schemes (from AOSP documentation knowledge; not downloaded in
F.10):

- v1/v2: JAR signing using a signing block in the APK plus a certificate.
- v2: APK Signing Block (signature algorithm id `0x7109871a`) with the v2
  signature (RSASSA-PKCS1-v1_5 / ECDSA / DSA over SHA-2) and a JAR signing
  block; the digest list covers the APK.
- v3: APK Signing Block (signature algorithm id `0xf05368c0`) with a SHA-256
  digest of the APK and the certificate chain; no v1/v2 support.
- v4 (Android 14+): an ` .idsig` file plus a JWS (JSON Web Signature).

Design constraints for F.11:

- Verification must be pure Rust (or use an existing workspace dependency);
  no AOSP/JDK download in F.10.
- Required components: ZIP parser (already available via `mark_apk_inspector`),
  signature block parser, X.509 certificate parsing, digest verification,
  and policy wiring into `ApkInspection.signature`.
- Proposed placement: a new crate/module (e.g.
  `android/apk-signature-verifier` or a module in `mai-package-manager`)
  providing a `SignatureVerifier` trait with `verify(&ApkBytes) -> Result<Verified, Invalid|Unsupported>`.
- Integration points: (1) `ApkBackend for ApkInstaller::inspect` sets
  `inspection.signature`; (2) `validate_inspection` then fails closed as it
  already does; (3) the low-level `ApkInstaller` install paths must stop
  bypassing the policy.

## 6. Current fail-closed proof summary

- `Unsupported` is never treated as `Verified` in the transaction policy
  (transaction.rs:1009-1022).
- `Verified` is never constructed anywhere in workspace source (grep evidence
  in the audit log; only `Unsupported` and the `Default` impl exist).
- The default `TransactionPolicy` rejects unverified signatures
  (transaction.rs:227-233).
- Residual: the low-level `ApkInstaller` public install APIs bypass the
  signature policy entirely (section 2).

No source changes were made in F.10.
