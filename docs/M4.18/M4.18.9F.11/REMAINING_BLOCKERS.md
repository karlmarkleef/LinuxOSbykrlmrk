# M4.18.9F.11 - Remaining Blockers

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Real APK Signature Scheme v2/v3 verifier

BLOCKED. Missing offline capability: `apksig`, or `x509` + `rsa`/
`ecdsa` crates (or an OpenSSL system library). None are present in
the H:-resident Cargo cache or system library directory. The low-level
bypass (A4) was closed instead; the default policy fails closed.

## 2. Workspace Clippy gate

FAIL (exit 101). ~152 clippy/rustc findings remain, including:

- dead_code (fields never read, functions never used),
- unused variables in stub/test code,
- `ptr_arg` (&PathBuf vs &Path),
- `arc_with_non_send_sync`,
- `await_holding_lock`,
- `field_reassign_with_default`,
- type complexity / large enum variant,
- deprecated `base64::encode`.

No broad `#[allow]` or lint-group disabling was used; the findings
require source or design changes.

## 3. Formatting gate

FAIL (exit 1). 125 files need reformatting (pre-existing repo-wide
rustfmt debt).

## 4. Independent audit

NOT RUN: xKCode (provider HTTP 521), Antigravity (CLI missing),
supplementary subagent audits (usage limit). Audit gate PARTIAL.

## 5. Registry concurrency tests (A1 test cases)

The deterministic concurrency tests required by the milestone
( simultaneous save interleavings, rollback-vs-save races, recovery
after interrupted update/uninstall) were not added. Existing
registry tests pass.

## 6. Lifecycle launch timeout / panic handling

Launch timeout handling and panic-path tests for lifecycle were not
added in this milestone.

## 7. Cross-package persistence atomicity

Pre-existing limitation: each Registry has its own `persist_lock`;
a save in one registry can still interleave with a save in another
registry.

## 8. Permission runtime enforcement

No Android runtime enforcement is available; the milestone requires
distinguishing policy state from runtime enforcement, which is not
demonstrated.
