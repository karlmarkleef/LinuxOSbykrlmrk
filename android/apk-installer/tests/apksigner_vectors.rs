//! Independent APK signature verification tests against APKs signed by
//! Google's official Android SDK `apksigner` (build-tools 36.1.0, v0.9).

use std::path::PathBuf;

use mark_apk_inspector::apk::inspect_apk;
use mark_apk_inspector::signature::{
    ApkSignatureAlgorithm, ApkSignatureScheme, ApkSignatureStatus, V3_BLOCK_ID,
};

const RSA_PRIMARY_SIGNER_SHA256: &str =
    "66b6e1079dee5bfa9fdfe20e1523c8cff169a968b5a5b40245453e606dcb997d";
const RSA_ALTERNATE_SIGNER_SHA256: &str =
    "33b3e03a66ab205e183ab51eed6160bf573215734423ef668a39b33bf2f2de34";
const EC_P256_SIGNER_SHA256: &str =
    "c3c05eb85f67ceb44ab1d9eff89310fda07ea880178f5f2cf1b8d1ad0d63aec3";

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/apksigner")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|err| panic!("read fixture {}: {err}", path.display()))
}

#[test]
fn verifies_official_apksigner_rsa_v2_only() {
    let bytes = fixture("rsa-v2.apk");
    let info = inspect_apk(&bytes).expect("inspect apksigner RSA v2 APK");
    assert_eq!(info.package_name, "org.example.demo");
    assert_eq!(info.version_code, Some(1));
    assert_eq!(
        info.launcher_activity.as_deref(),
        Some("org.example.demo.MainActivity")
    );
    match info.signature {
        ApkSignatureStatus::Verified(details) => {
            assert_eq!(details.scheme, ApkSignatureScheme::V2);
            assert_eq!(details.signer_certificate_sha256, RSA_PRIMARY_SIGNER_SHA256);
        }
        other => panic!("expected verified v2 signature, got {other:?}"),
    }
}

#[test]
fn verifies_official_apksigner_rsa_v3_only() {
    let bytes = fixture("rsa-v3.apk");
    let info = inspect_apk(&bytes).expect("inspect apksigner RSA v3 APK");
    match info.signature {
        ApkSignatureStatus::Verified(details) => {
            assert_eq!(details.scheme, ApkSignatureScheme::V3);
            assert_eq!(details.signer_certificate_sha256, RSA_PRIMARY_SIGNER_SHA256);
        }
        other => panic!("expected verified v3 signature, got {other:?}"),
    }
}

#[test]
fn verifies_official_apksigner_rsa_v2_and_v3_with_stripping_protection() {
    let bytes = fixture("rsa-v2v3.apk");
    let info = inspect_apk(&bytes).expect("inspect apksigner RSA v2+v3 APK");
    match info.signature {
        ApkSignatureStatus::Verified(details) => {
            assert_eq!(details.scheme, ApkSignatureScheme::V2AndV3);
            assert_eq!(details.signer_certificate_sha256, RSA_PRIMARY_SIGNER_SHA256);
        }
        other => panic!("expected verified v2+v3 signature, got {other:?}"),
    }
}

#[test]
fn verifies_official_apksigner_ecdsa_p256_v2_and_v3() {
    let bytes = fixture("ec-p256-v2v3.apk");
    let info = inspect_apk(&bytes).expect("inspect apksigner ECDSA P-256 v2+v3 APK");
    match info.signature {
        ApkSignatureStatus::Verified(details) => {
            assert_eq!(details.scheme, ApkSignatureScheme::V2AndV3);
            assert_eq!(details.signer_certificate_sha256, EC_P256_SIGNER_SHA256);
        }
        other => panic!("expected verified ECDSA P-256 v2+v3 signature, got {other:?}"),
    }
}

#[test]
fn distinguishes_same_signer_update_from_different_signer_update() {
    let v1 = inspect_apk(&fixture("rsa-v2v3.apk")).expect("inspect v1");
    let v2_same = inspect_apk(&fixture("rsa-v2v3-update-v2.apk")).expect("inspect v2 same");
    let v2_diff =
        inspect_apk(&fixture("rsa-v2v3-different-signer-v2.apk")).expect("inspect v2 diff");

    assert_eq!(v1.package_name, v2_same.package_name);
    assert_eq!(v2_same.version_code, Some(2));
    assert_eq!(v2_diff.version_code, Some(2));

    let s1 = match v1.signature {
        ApkSignatureStatus::Verified(d) => d.signer_certificate_sha256,
        other => panic!("unexpected v1 status: {other:?}"),
    };
    let s2_same = match v2_same.signature {
        ApkSignatureStatus::Verified(d) => d.signer_certificate_sha256,
        other => panic!("unexpected v2 same status: {other:?}"),
    };
    let s2_diff = match v2_diff.signature {
        ApkSignatureStatus::Verified(d) => d.signer_certificate_sha256,
        other => panic!("unexpected v2 diff status: {other:?}"),
    };

    assert_eq!(s1, RSA_PRIMARY_SIGNER_SHA256);
    assert_eq!(s2_same, RSA_PRIMARY_SIGNER_SHA256);
    assert_eq!(s2_diff, RSA_ALTERNATE_SIGNER_SHA256);
    assert_ne!(s1, s2_diff);
}

#[test]
fn reports_unsigned_for_unsigned_fixture() {
    let bytes = fixture("unsigned.apk");
    let info = inspect_apk(&bytes).expect("inspect unsigned APK");
    assert_eq!(info.signature, ApkSignatureStatus::Unsigned);
}

#[test]
fn rejects_tampered_content_after_apksigner_signing() {
    let mut bytes = fixture("rsa-v2v3.apk");
    // Locate the stored `classes.dex` payload marker and flip a byte inside it.
    let marker = b"dex\n035\x00";
    let pos = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .expect("locate classes.dex marker in APK");
    bytes[pos + marker.len() + 2] ^= 0x01;

    let info = inspect_apk(&bytes).expect("ZIP structure still parses after payload byte flip");
    match info.signature {
        ApkSignatureStatus::Invalid(reason) => {
            assert!(
                reason.contains("digest") || reason.contains("mismatch"),
                "unexpected tamper error: {reason}"
            );
        }
        other => panic!("tampered APK must be rejected as Invalid, got {other:?}"),
    }
}

#[test]
fn rejects_corrupted_signature_bytes_in_apksigner_fixture() {
    let mut bytes = fixture("rsa-v2.apk");
    // Find EOCD -> central directory offset -> APK Signing Block -> flip a byte
    // near the end of the v2 block (inside the signature / public key region).
    let eocd = bytes
        .windows(4)
        .rposition(|w| w == [0x50, 0x4b, 0x05, 0x06])
        .expect("EOCD");
    let cd_offset = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let blk_size =
        u64::from_le_bytes(bytes[cd_offset - 24..cd_offset - 16].try_into().unwrap()) as usize;
    let blk_start = cd_offset - blk_size - 8;
    // First pair is v2 block: [u64 len][u32 id][value...]
    let pair_len =
        u64::from_le_bytes(bytes[blk_start + 8..blk_start + 16].try_into().unwrap()) as usize;
    // Flip a byte inside the RSA signature region (around middle-end of v2 value).
    let flip_pos = blk_start + 16 + pair_len - 350;
    bytes[flip_pos] ^= 0xff;

    let info = inspect_apk(&bytes).expect("ZIP structure still parses after signature corruption");
    assert!(
        matches!(info.signature, ApkSignatureStatus::Invalid(_)),
        "corrupted signature must fail closed as Invalid, got {:?}",
        info.signature
    );
}

#[test]
fn enforces_v2_stripping_protection_when_v3_block_is_stripped() {
    let original = fixture("rsa-v2v3.apk");
    let eocd = original
        .windows(4)
        .rposition(|w| w == [0x50, 0x4b, 0x05, 0x06])
        .expect("EOCD");
    let cd_offset = u32::from_le_bytes(original[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let blk_size =
        u64::from_le_bytes(original[cd_offset - 24..cd_offset - 16].try_into().unwrap()) as usize;
    let blk_start = cd_offset - blk_size - 8;

    // Rebuild the signing block keeping every pair except V3_BLOCK_ID.
    let mut new_pairs = Vec::new();
    let mut pos = blk_start + 8;
    let pairs_end = cd_offset - 24;
    let mut stripped_v3 = false;
    while pos < pairs_end {
        let len = u64::from_le_bytes(original[pos..pos + 8].try_into().unwrap()) as usize;
        let id = u32::from_le_bytes(original[pos + 8..pos + 12].try_into().unwrap());
        if id == V3_BLOCK_ID {
            stripped_v3 = true;
        } else {
            new_pairs.extend_from_slice(&original[pos..pos + 8 + len]);
        }
        pos += 8 + len;
    }
    assert!(stripped_v3, "fixture must contain a v3 block to strip");

    let new_blk_size = (new_pairs.len() + 24) as u64;
    let mut rebuilt = Vec::new();
    rebuilt.extend_from_slice(&original[..blk_start]);
    rebuilt.extend_from_slice(&new_blk_size.to_le_bytes());
    rebuilt.extend_from_slice(&new_pairs);
    rebuilt.extend_from_slice(&new_blk_size.to_le_bytes());
    rebuilt.extend_from_slice(b"APK Sig Block 42");
    let new_cd_offset = rebuilt.len() as u32;
    rebuilt.extend_from_slice(&original[cd_offset..]);
    let new_eocd = rebuilt.len() - (original.len() - eocd);
    rebuilt[new_eocd + 16..new_eocd + 20].copy_from_slice(&new_cd_offset.to_le_bytes());

    let info = inspect_apk(&rebuilt).expect("rebuilt stripped APK parses structurally");
    match info.signature {
        ApkSignatureStatus::Invalid(reason) => {
            assert!(
                reason.contains("stripping protection"),
                "expected stripping protection rejection, got: {reason}"
            );
        }
        other => {
            panic!("stripped v3 block must be rejected by v2 stripping protection, got {other:?}")
        }
    }
}

#[test]
fn rejects_nonzero_trailing_bytes_in_v2_signed_data() {
    let mut bytes = fixture("rsa-v2.apk");
    let eocd = bytes
        .windows(4)
        .rposition(|w| w == [0x50, 0x4b, 0x05, 0x06])
        .expect("EOCD");
    let cd_offset = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let blk_size =
        u64::from_le_bytes(bytes[cd_offset - 24..cd_offset - 16].try_into().unwrap()) as usize;
    let blk_start = cd_offset - blk_size - 8;
    // Locate v2 block value -> signers -> signer[0] -> signed_data (ends with 4 zero bytes).
    let v2_val_start = blk_start + 8 + 8 + 4;
    let signer0_start = v2_val_start + 4 + 4;
    let sd_len =
        u32::from_le_bytes(bytes[signer0_start..signer0_start + 4].try_into().unwrap()) as usize;
    let sd_end = signer0_start + 4 + sd_len;
    assert_eq!(&bytes[sd_end - 4..sd_end], &[0, 0, 0, 0]);
    bytes[sd_end - 1] = 0x01;

    let info = inspect_apk(&bytes).expect("ZIP structure parses");
    assert!(
        matches!(info.signature, ApkSignatureStatus::Invalid(_)),
        "non-zero trailing bytes in v2 signed_data must fail closed, got {:?}",
        info.signature
    );
}

fn cached_waydroid_apk(filename: &str) -> Option<Vec<u8>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../builds/cache/waydroid-apks")
        .join(filename);
    if !path.exists() {
        eprintln!("skipping cached APK test: {} not present", path.display());
        return None;
    }
    Some(
        std::fs::read(&path)
            .unwrap_or_else(|err| panic!("read cached APK {}: {err}", path.display())),
    )
}

#[test]
fn verifies_real_cached_fossify_notes_x509_v1_apk() {
    let Some(bytes) = cached_waydroid_apk("fossify-notes.apk") else {
        return;
    };
    let info = inspect_apk(&bytes).expect("inspect cached fossify-notes.apk");
    match &info.signature {
        ApkSignatureStatus::Verified(details) => {
            assert_eq!(details.scheme, ApkSignatureScheme::V2);
            assert_eq!(
                details.signer_certificate_sha256,
                "affdb124d3f4720c2f98dbca9eacba0514fba4306e20a2786c861c3c0d6ff292"
            );
            assert_eq!(
                details.algorithms,
                vec![ApkSignatureAlgorithm::RsaPkcs1Sha256]
            );
            eprintln!(
                "fossify-notes.apk verified: package={} scheme={} signer={} algorithms={:?}",
                info.package_name,
                details.scheme.as_str(),
                details.signer_certificate_sha256,
                details.algorithms
            );
        }
        other => panic!("expected fossify-notes.apk (X.509 v1) to verify, got {other:?}"),
    }
}

#[test]
fn verifies_real_cached_opencalculator_x509_v3_apk() {
    let Some(bytes) = cached_waydroid_apk("opencalculator.apk") else {
        return;
    };
    let info = inspect_apk(&bytes).expect("inspect cached opencalculator.apk");
    match &info.signature {
        ApkSignatureStatus::Verified(details) => {
            assert_eq!(details.scheme, ApkSignatureScheme::V2AndV3);
            assert_eq!(
                details.signer_certificate_sha256,
                "8c665588447d26aeb150e7f3fdc8417c0f44bfe30bc165dafd4c6176055dc54d"
            );
            assert_eq!(
                details.algorithms,
                vec![ApkSignatureAlgorithm::RsaPkcs1Sha256]
            );
            eprintln!(
                "opencalculator.apk verified: package={} scheme={} signer={} algorithms={:?}",
                info.package_name,
                details.scheme.as_str(),
                details.signer_certificate_sha256,
                details.algorithms
            );
        }
        other => panic!("expected opencalculator.apk (X.509 v3) to verify, got {other:?}"),
    }
}
