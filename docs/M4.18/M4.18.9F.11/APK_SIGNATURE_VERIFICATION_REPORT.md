# M4.18.9F.11 - APK Signature Verification Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope

F.11A required a real APK Signature Scheme v2/v3 verifier or an
explicit technical blocker, plus closure of the low-level bypass.

## 2. Bypass closure (implemented)

File: `android/mai-package-manager/src/apk_installer.rs`.

The low-level public installation/update entry points were demoted
to `pub(crate)`:

- `install_apk`
- `install_apk_after_permission_review`
- `install_apk_after_permission_review_checked`
- `update_package`
- `update_package_after_permission_review`

No external callers existed. The only public installation/update
path is the journaled transaction path
(`PackageTransactionManager` / `PackageBackend`
implementations), which enforces the signature policy before the
registry is mutated.

## 3. Real verifier (BLOCKED)

Required capability: an offline-capable APK signature library
(`apksig`, or `x509`/`rsa`/`ecdsa` crates for Scheme v2/v3 parsing and
verification, or an OpenSSL system library for direct crypto use).

Checked (offline only):

- Cargo cache candidates (`/mnt/h/MarkLinuxRust/cargo-home/registry/src/`):
  no `apksig`, no `x509`, no `rsa`/`ecdsa`, no `openssl-sys`.
- System libraries (`/mnt/h/MarkLinuxRust/system-libs/`):
  only `libseccomp.so`; no OpenSSL.
- No dependency was added (would require a download).

Exact missing capability: crates `apksig` (or `x509` + `rsa`/`ecdsa`
crates, or `openssl`/`openssl-sys`) and an OpenSSL system library.

Consequence: no real cryptographic signature verification is
implemented. The verifier tests required by the milestone (valid
supported signature, modified APK, invalid signature, missing
signature, malformed/truncated signing block, unsupported algorithm,
certificate/key mismatch, incompatible update certificate, direct
low-level installer invocation) could not be executed. This feature
remains BLOCKED and is recorded here.

The default transaction policy still fails closed: an
unsupported/absent signature verification is never treated as
verified.

## 4. Journal and durability

The transaction journal write is durable (temp file, `sync_all`,
rename, parent directory `sync_all`) as described in
`REGISTRY_ATOMICITY_REPORT.md`.
