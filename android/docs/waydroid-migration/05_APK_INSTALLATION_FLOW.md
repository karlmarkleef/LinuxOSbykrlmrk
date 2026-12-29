# APK Installation Flow

## Installation Pipeline

```
Double-click APK
      |
      v
LEOS APK Installer (apk-installer CLI)
      |
      v
1. APK Structural Inspection
   - Binary XML parsing
   - Resource pool validation
   - Manifest metadata extraction
   - ABI detection
   - Size limits (512 MiB max)
      |
      v
2. Signature Verification (v2/v3)
   - RSA-PSS SHA-256/512 (0x0101/0x0102)
   - RSA-PKCS1 SHA-256/512 (0x0103/0x0104)
   - ECDSA P-256 SHA-256 (0x0201)
   - Rejected: DSA, ECDSA-SHA512, Verity, v3.1, proof-of-rotation, multiple signers
   - Fail-closed on any failure
      |
      v
3. ABI Compatibility Inspection
   - x86_64 native: supported
   - ARM64: needs translation (libndk)
   - ARM32: not supported by Waydroid
      |
      v
4. User Confirmation
   - Review requested permissions
   - Confirm installation
      |
      v
5. MAI Package Bridge (PackageTransactionManager)
   - Signature policy check
   - Transaction authorization
   - Journal intent before mutation
      |
      v
6. Waydroid Adapter
   - Ensure session running
   - `waydroid app install <apk>`
      |
      v
7. Android Package Manager (inside container)
   - Actual APK installation
   - Source of truth for installed packages
      |
      v
8. Application Registry Synchronization
   - commit_fresh_install / commit_verified_install
   - Cache only; PM is source of truth
      |
      v
9. LEOS Launcher
   - App appears in application menu
   - Window integration via Hyprland
```

## Signature Verification Status

| Status | Meaning | Action |
|--------|---------|--------|
| `Unsigned` | No v2/v3 signing block | Fail-closed unless policy opts out |
| `Verified(VerifiedApkSignature)` | Cryptographic verification passed | Allow installation |
| `Invalid(reason)` | Signing block present but verification failed | Reject installation |
| `Unsupported(reason)` | Unsupported algorithm/scheme (v3.1, DSA, etc.) | Fail-closed |

## Package State Distinctions

| Term | Meaning | Verified By |
|------|---------|-------------|
| APK analyzed | Structural inspection complete | `inspect_apk()` returns `ApkInfo` |
| Signature verified | Cryptographic v2/v3 verification passed | `ApkSignatureStatus::Verified` |
| Android accepts | `waydroid app install` returns success | Waydroid CLI exit code |
| Installed successfully | Android PM confirms package present | `pm list packages` |
| Runs successfully | App launches and window appears | `waydroid app launch` + window event |

## Supported Formats

| Format | Status | Notes |
|--------|--------|-------|
| Single `.apk` | ✅ Supported | Full inspection + verification + installation |
| APK update | ✅ Supported | `pm install -r` via Waydroid |
| APK removal | ✅ Supported | `waydroid app remove` |
| Split APK (`.apks`) | ❌ Not supported | Waydroid CLI doesn't support `install-multiple` |
| `.xapk` | ❌ Not supported | Not a standard Android format |
| Malformed APK | ❌ Rejected | Inspector rejects invalid structure |
| Invalid signature | ❌ Rejected | Fail-closed signature verification |
| ABI mismatch | ❌ Rejected | Inspector detects unsupported ABIs |

## Registry Synchronization

After Android PM confirms installation:

```rust
// MAI Registry is updated as a cache, not source of truth
registry.commit_fresh_install(metadata, config, apk_path).await?;
```

Key invariants:
1. Registry entry set to `Installed` ONLY after Android PM confirms
2. Failed install never leaves `Installed` entry
3. Failed update restores previous Registry snapshot
4. Unknown metadata stored as `None`/`0`/empty, never fabricated
5. Registry queried via `waydroid app list` to detect drift

## Testing

Unit tests cover:
- APK inspection (valid/invalid ARM64/x86_64)
- Package list matching (exact identity)
- Permission review (complete requested set required)
- SDK/ABI property parsing (no defaults)
- Version code parsing (no defaults)
- Installation without container = PermissionDenied
- Validation without container works

**Mock tests** verify logic only. Runtime installation requires Waydroid.
