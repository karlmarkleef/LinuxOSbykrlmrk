# F.13 APK Signature Trust Boundary

Milestone: M4.18.9F.13 (Task E, F-9)
Status: **TRUST BOUNDARY SEALED (source + tests); REAL v2/v3 VERIFIER BLOCKED**

This report covers the APK signature trust model: how `Verified` is constructed,
whether external callers can fabricate it, how install/update enforce it, and
what remains blocked.

---

## 1. Types

`SignatureVerification` (`mai-package-manager/src/types.rs:150-240`):

- `Unsupported` (default) — no verifier ran.
- `Invalid(String)` — a verifier rejected the APK.
- `Verified { verifier: VerifiedSignature }` — a verifier accepted the APK.

`VerifiedSignature` (`types.rs:126-148`):

- private `verifier: String` field;
- no public constructor;
- only `for_tests` is `pub(crate)` and `#[cfg(test)]` (`:137-142`);
- `verifier()` is a read-only accessor.

There is no production constructor because no verifier backend exists in this
workspace. A real verifier must be integrated inside this crate (or given an
explicit, reviewed constructor) — external crates cannot mint `Verified`.

## 2. Forgery resistance

- Compile-fail doctest: downstream code cannot construct
  `VerifiedSignature { verifier: ... }` because the field is private
  (`types.rs:118-125`).
- `SignatureVerification` has a hand-written `Deserialize` implementation
  (`types.rs:172-240`). It accepts the externally tagged `Unsupported` and
  `Invalid` forms and **rejects any `Verified` payload**, including
  `{"Verified":{"verifier":"forged"}}`, with an explicit error.
- `Verified` is serializable but deliberately not deserializable; verified
  state is not transferable data.
- Tests:
  - `verified_signature_serializes_but_never_deserializes` (`types.rs:245`).
  - `forged_verified_payload_is_rejected` (`:262`).
  - `unverified_states_round_trip` (`:273`).

Residual **S-1 (Info):** an in-crate caller can construct `Verified` in test
builds via `VerifiedSignature::for_tests`; test-only code is not a production
path. No public/test-agnostic constructor exists.

## 3. Install and update enforcement

`TransactionPolicy` (`transaction.rs:368-406`):

- `require_verified_signature: true` by default;
- `allow_downgrade: false` by default;
- `allowing_unverified_signatures()` is the explicit opt-out constructor.

`validate_inspection` (`transaction.rs:1189-1229`):

- `Verified` → policy satisfied;
- `Unsupported` + `require_verified_signature == true` → `VerificationFailed`
  (fail-closed);
- `Unsupported` + explicit opt-out → warning only;
- `Invalid` → `VerificationFailed`.

Because the production inspector always reports `Unsupported`
(`transaction.rs:284-286`), the default configuration **refuses every APK
install** until a real verifier exists. APK install is therefore fail-closed.
The test `install_fails_closed_when_signature_verification_is_unsupported`
(`transaction.rs:1958` area) proves this.

## 4. Update identity, downgrade, unknown versions

- Update requires a registry entry for the inspected package
  (`transaction.rs:636-645`) and package-manager confirmation that it is
  installed (`:652-657`).
- Downgrade: when `allow_downgrade == false`, `candidate < installed` is
  rejected (`:663-673`).
- Unknown installed or candidate version code fails closed unless
  `allow_downgrade == true` (`:674-682`), because a non-downgrade cannot be
  proven.
- After install/update, `verify_installed_version` (`:1168-1187`) compares the
  inspected version with the package manager's reported version. A known
  expected version that the package manager cannot confirm is
  `VerificationFailed`, not a warning.
- Tests:
  - `update_rejects_downgrade_and_preserves_installed_version` (`:2101`).
  - `update_fails_closed_when_installed_version_is_unknown` (`:2674`).
  - `update_fails_closed_when_candidate_version_is_unknown` (`:2708`).
  - `update_with_unknown_versions_requires_explicit_downgrade_opt_in`
    (`:2721`).
  - `install_fails_closed_when_package_manager_cannot_confirm_version`
    (`:2757`).
  - `recovery_restores_snapshot_when_both_version_codes_are_unknown`
    (`:2583`).

## 5. Signer continuity (BLOCKED)

There is no signer identity in `ApkInspection` beyond the
`SignatureVerification` state, and no persisted signer fingerprint in the
registry metadata. Therefore an update **cannot** currently prove:

- the new APK is signed by the same signer as the installed version;
- the signer is known/trusted beyond "some verifier accepted it";
- the signing certificate lineage (rotation) is valid.

Real APK Signature Scheme v2/v3 verification, certificate parsing, and signer
continuity are **BLOCKED**: no offline crypto dependency/backend is available in
the H:-only cache, and adding one was out of F.13 scope. This is a feature
blocker, not a source regression: the default policy fails closed, so an
unverified APK cannot be installed silently. It must be resolved before A1.0
can claim signed APK installation.

## 6. Verdict

| Invariant | Result |
|---|---|
| External caller cannot fabricate `Verified` | **PASS (source + compile-fail + serde tests)** |
| Forged serialized `Verified` is rejected | **PASS (test)** |
| Unverified APK install fails closed by default | **PASS (source + test)** |
| Downgrade/unknown-version checks fail closed | **PASS (source + tests)** |
| Signer continuity / trusted signer identity | **BLOCKED** (no verifier/cert backend) |
| Real APK Signature Scheme v2/v3 verification | **BLOCKED** |
| Runtime verification of signed installs | **NOT RUNTIME VERIFIED** |
