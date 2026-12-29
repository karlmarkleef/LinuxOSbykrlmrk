//! APK Signature Scheme v2/v3 verification primitives.
//!
//! This module implements the parts of the Android APK Signature Scheme that
//! can be verified with the offline-only crypto backend (a self-contained
//! strict ASN.1 DER X.509 v1/v2/v3 parser paired with `ring` and `sha2`).
//!
//! Verification model (TOFU, matching the Android package manager):
//!
//! * The first certificate in the signer block is the signer (X.509 v1, v2,
//!   and v3 certificates are supported).
//! * The signer's public key is taken from that certificate.
//! * The embedded signer public key must be byte-identical to the
//!   certificate's SubjectPublicKeyInfo.
//! * Every signature record must verify over the signer's signed data.
//! * Every signature algorithm must have exactly one matching content
//!   digest, and the content digest must match the APK bytes.
//! * Optional non-signature metadata IDs in the APK Signing Block (such as
//!   AGP Dependency Info, Source Stamp, or Frosting blocks) are ignored per
//!   the Android APK Signature Scheme v2/v3 specification, while alignment
//!   padding (`0x42726577`) is validated to contain only zero bytes.
//!
//! Supported algorithms (APK Signature Scheme v2/v3):
//!
//! * RSA-PSS with SHA-256 / SHA-512 (0x0101 / 0x0102, legacy rsaEncryption
//!   keys, 2048–8192 bits),
//! * RSA-PKCS1 v1.5 with SHA-256 / SHA-512 (0x0103 / 0x0104, 2048–8192 bits),
//! * ECDSA with SHA-256 over P-256 or P-384 (0x0201).
//!
//! Unsupported algorithms (DSA, ECDSA SHA-512, Verity, v3.1,
//! proof-of-rotation, multiple signers) fail closed.

use rustls_pki_types::alg_id;
use sha2::{Digest, Sha256, Sha512};

/// Upper bound for the whole signing block (both size fields, the magic and
/// all ID/value pairs).
pub const MAX_SIGNING_BLOCK_BYTES: usize = 64 * 1024 * 1024;

/// v2 signing block ID.
pub const V2_BLOCK_ID: u32 = 0x7109_871a;
/// v3 signing block ID.
pub const V3_BLOCK_ID: u32 = 0xf053_68c0;
/// v3.1 signing block ID.
pub const V31_BLOCK_ID: u32 = 0x1b93_ad61;
/// Android APK Signing Block alignment padding ID (must contain all zero bytes).
pub const VERITY_PADDING_BLOCK_ID: u32 = 0x4272_6577;
/// proof-of-rotation attribute ID.
pub const PROOF_OF_ROTATION_ID: u32 = 0x3ba0_6f8c;
/// APK Signature Scheme v2/v3 stripping protection attribute ID.
pub const STRIPPING_PROTECTION_ATTR_ID: u32 = 0xbeef_f00d;

/// Magic bytes at the end of the signing block.
pub const APK_SIG_BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";

const CHUNK_SIZE: usize = 1024 * 1024;
const MAX_CERT_BYTES: usize = 1024 * 1024;
const MAX_CERT_COUNT: usize = 16;
const MAX_SIGNATURE_COUNT: usize = 16;
const MAX_DIGEST_COUNT: usize = 64;
const MAX_ATTRIBUTE_COUNT: usize = 64;

/// Which APK signing scheme a verified signer belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApkSignatureScheme {
    V2,
    V3,
    V2AndV3,
}

impl ApkSignatureScheme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::V2 => "v2",
            Self::V3 => "v3",
            Self::V2AndV3 => "v2+v3",
        }
    }
}

/// Signature algorithms supported by this verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApkSignatureAlgorithm {
    RsaPssSha256,
    RsaPssSha512,
    RsaPkcs1Sha256,
    RsaPkcs1Sha512,
    EcdsaP256Sha256,
}

impl ApkSignatureAlgorithm {
    pub fn from_id(id: u32) -> Option<Self> {
        match id {
            0x0101 => Some(Self::RsaPssSha256),
            0x0102 => Some(Self::RsaPssSha512),
            0x0103 => Some(Self::RsaPkcs1Sha256),
            0x0104 => Some(Self::RsaPkcs1Sha512),
            0x0201 => Some(Self::EcdsaP256Sha256),
            _ => None,
        }
    }

    pub fn id(self) -> u32 {
        match self {
            Self::RsaPssSha256 => 0x0101,
            Self::RsaPssSha512 => 0x0102,
            Self::RsaPkcs1Sha256 => 0x0103,
            Self::RsaPkcs1Sha512 => 0x0104,
            Self::EcdsaP256Sha256 => 0x0201,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RsaPssSha256 => "0x0101",
            Self::RsaPssSha512 => "0x0102",
            Self::RsaPkcs1Sha256 => "0x0103",
            Self::RsaPkcs1Sha512 => "0x0104",
            Self::EcdsaP256Sha256 => "0x0201",
        }
    }

    fn uses_sha512(self) -> bool {
        matches!(self, Self::RsaPssSha512 | Self::RsaPkcs1Sha512)
    }

    fn ring_algorithm(
        self,
        spki_alg_inner: &[u8],
    ) -> SigResult<&'static dyn ring::signature::VerificationAlgorithm> {
        match self {
            Self::RsaPssSha256 if spki_alg_inner == alg_id::RSA_ENCRYPTION.as_ref() => {
                Ok(&ring::signature::RSA_PSS_2048_8192_SHA256)
            }
            Self::RsaPssSha512 if spki_alg_inner == alg_id::RSA_ENCRYPTION.as_ref() => {
                Ok(&ring::signature::RSA_PSS_2048_8192_SHA512)
            }
            Self::RsaPkcs1Sha256 if spki_alg_inner == alg_id::RSA_ENCRYPTION.as_ref() => {
                Ok(&ring::signature::RSA_PKCS1_2048_8192_SHA256)
            }
            Self::RsaPkcs1Sha512 if spki_alg_inner == alg_id::RSA_ENCRYPTION.as_ref() => {
                Ok(&ring::signature::RSA_PKCS1_2048_8192_SHA512)
            }
            Self::EcdsaP256Sha256 if spki_alg_inner == alg_id::ECDSA_P256.as_ref() => {
                Ok(&ring::signature::ECDSA_P256_SHA256_ASN1)
            }
            Self::EcdsaP256Sha256 if spki_alg_inner == alg_id::ECDSA_P384.as_ref() => {
                Ok(&ring::signature::ECDSA_P384_SHA256_ASN1)
            }
            _ => invalid("signer public key algorithm does not match signature algorithm"),
        }
    }
}

/// Details of a verified APK signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedApkSignature {
    /// The highest scheme present in the signing block.
    pub scheme: ApkSignatureScheme,
    /// SHA-256 of the signer (first) certificate DER.
    pub signer_certificate_sha256: String,
    /// All supported signature algorithms of the verified signers.
    pub algorithms: Vec<ApkSignatureAlgorithm>,
}

/// Result of APK signature verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApkSignatureStatus {
    /// No v2/v3 signing block was present.
    Unsigned,
    /// At least one v2/v3 signing block verified completely.
    Verified(VerifiedApkSignature),
    /// A signing block was present but verification failed.
    Invalid(String),
    /// A signing block was present but its scheme/algorithm is unsupported.
    Unsupported(String),
}

impl ApkSignatureStatus {
    pub fn status(&self) -> &'static str {
        match self {
            Self::Unsigned => "unsigned",
            Self::Verified(_) => "verified",
            Self::Invalid(_) => "invalid",
            Self::Unsupported(_) => "unsupported",
        }
    }
}

#[derive(Debug)]
enum SigError {
    Invalid(String),
    Unsupported(String),
}

type SigResult<T> = Result<T, SigError>;

fn invalid<T>(message: impl Into<String>) -> SigResult<T> {
    Err(SigError::Invalid(message.into()))
}

fn unsupported<T>(message: impl Into<String>) -> SigResult<T> {
    Err(SigError::Unsupported(message.into()))
}

// ---------------------------------------------------------------------------
// Bounded readers for the length-prefixed signing structures
// ---------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn remaining(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], SigError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| SigError::Invalid("length overflow".into()))?;
        if end > self.data.len() {
            return Err(SigError::Invalid("length exceeds available data".into()));
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, SigError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u32_len(&mut self) -> Result<&'a [u8], SigError> {
        let len = self.u32()? as usize;
        self.take(len)
    }
}

fn read_u32_le(data: &[u8], offset: usize) -> Result<u32, SigError> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| SigError::Invalid("u32 read out of bounds".into()))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64_le(data: &[u8], offset: usize) -> Result<u64, SigError> {
    let bytes = data
        .get(offset..offset + 8)
        .ok_or_else(|| SigError::Invalid("u64 read out of bounds".into()))?;
    Ok(u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

// ---------------------------------------------------------------------------
// Signing block discovery
// ---------------------------------------------------------------------------

struct SigningBlock<'a> {
    start: usize,
    end: usize,
    pairs: Vec<(u32, &'a [u8])>,
}

fn find_signing_block<'a>(
    data: &'a [u8],
    cd_offset: usize,
) -> Result<Option<SigningBlock<'a>>, SigError> {
    if cd_offset > data.len() || cd_offset < 32 {
        return Ok(None);
    }
    if &data[cd_offset - 16..cd_offset] != APK_SIG_BLOCK_MAGIC {
        return Ok(None);
    }
    let tail = read_u64_le(data, cd_offset - 24)?;
    let total = tail
        .checked_add(8)
        .ok_or_else(|| SigError::Invalid("signing block size overflow".into()))?;
    if total > MAX_SIGNING_BLOCK_BYTES as u64 {
        return Err(SigError::Invalid(
            "signing block exceeds the 64 MiB limit".into(),
        ));
    }
    let total = total as usize;
    let start = cd_offset
        .checked_sub(total)
        .ok_or_else(|| SigError::Invalid("signing block start underflow".into()))?;
    let head = read_u64_le(data, start)?;
    if head != tail {
        return Err(SigError::Invalid(
            "signing block size fields disagree".into(),
        ));
    }
    let pairs_end = cd_offset - 24;
    let mut pos = start + 8;
    let mut pairs: Vec<(u32, &'a [u8])> = Vec::new();
    while pos < pairs_end {
        if pos + 8 > pairs_end {
            return Err(SigError::Invalid(
                "signing block pair header is truncated".into(),
            ));
        }
        let raw_len = read_u64_le(data, pos)?;
        let len = usize::try_from(raw_len).map_err(|_| {
            SigError::Invalid("signing block pair exceeds addressable bounds".into())
        })?;
        if len < 4 {
            return Err(SigError::Invalid("signing block pair is too small".into()));
        }
        let id_pos = pos + 8;
        let pair_end = id_pos
            .checked_add(len)
            .ok_or_else(|| SigError::Invalid("signing block pair length overflow".into()))?;
        if pair_end > pairs_end {
            return Err(SigError::Invalid(
                "signing block pair exceeds block bounds".into(),
            ));
        }
        let id = read_u32_le(data, id_pos)?;
        if pairs.iter().any(|(existing, _)| *existing == id) {
            return Err(SigError::Invalid("duplicate signing block id".into()));
        }
        pairs.push((id, &data[id_pos + 4..pair_end]));
        pos = pair_end;
    }
    Ok(Some(SigningBlock {
        start,
        end: cd_offset,
        pairs,
    }))
}

// ---------------------------------------------------------------------------
// Scheme block model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SchemeVersion {
    V2,
    V3,
}

struct Signer {
    signed_data: Vec<u8>,
    signatures: Vec<SignatureRecord>,
    public_key: Vec<u8>,
    digests: Vec<DigestRecord>,
    certificates: Vec<Vec<u8>>,
    attributes: Vec<(u32, Vec<u8>)>,
    algorithms: Vec<ApkSignatureAlgorithm>,
}

struct SignatureRecord {
    algorithm_id: u32,
    signature: Vec<u8>,
}

struct DigestRecord {
    algorithm_id: u32,
    digest: Vec<u8>,
}

struct SchemeCheck {
    scheme: ApkSignatureScheme,
    signer_certificate: Vec<u8>,
    attributes: Vec<(u32, Vec<u8>)>,
    algorithms: Vec<ApkSignatureAlgorithm>,
}

pub(crate) fn verify_apk_signature(
    data: &[u8],
    cd_offset: usize,
    eocd_position: usize,
) -> ApkSignatureStatus {
    match verify_apk_signature_inner(data, cd_offset, eocd_position) {
        Ok(status) => status,
        Err(error) => match error {
            SigError::Invalid(message) => ApkSignatureStatus::Invalid(message),
            SigError::Unsupported(message) => ApkSignatureStatus::Unsupported(message),
        },
    }
}

fn verify_apk_signature_inner(
    data: &[u8],
    cd_offset: usize,
    eocd_position: usize,
) -> SigResult<ApkSignatureStatus> {
    let Some(block) = find_signing_block(data, cd_offset)? else {
        return Ok(ApkSignatureStatus::Unsigned);
    };
    if block.pairs.iter().any(|(id, _)| *id == V31_BLOCK_ID) {
        return unsupported("APK Signature Scheme v3.1 blocks are not supported");
    }
    for (id, value) in &block.pairs {
        if *id == VERITY_PADDING_BLOCK_ID && value.iter().any(|byte| *byte != 0) {
            return invalid("APK signing block padding contains non-zero bytes");
        }
        // Per the Android APK Signature Scheme v2/v3 specification, unknown
        // optional non-signature metadata IDs (e.g., AGP Dependency Info
        // 0x504B4453, Source Stamp 0x2B09189E / 0x6DFF800D, Frosting
        // 0x2146444E) are ignored during signature verification.
    }
    let v2 = block
        .pairs
        .iter()
        .find(|(id, _)| *id == V2_BLOCK_ID)
        .map(|(_, value)| *value);
    let v3 = block
        .pairs
        .iter()
        .find(|(id, _)| *id == V3_BLOCK_ID)
        .map(|(_, value)| *value);
    if v2.is_none() && v3.is_none() {
        return unsupported("signing block contains no APK v2 or v3 scheme");
    }
    let mut schemes: Vec<SchemeCheck> = Vec::new();
    if let Some(value) = v2 {
        let check = verify_scheme_block(
            value,
            SchemeVersion::V2,
            data,
            block.start,
            block.end,
            eocd_position,
        )?;
        for (attr_id, attr_value) in &check.attributes {
            if *attr_id == STRIPPING_PROTECTION_ATTR_ID {
                let expected_scheme = <[u8; 4]>::try_from(attr_value.as_slice())
                    .map(u32::from_le_bytes)
                    .map_err(|_| {
                        SigError::Invalid("malformed APK v2 stripping protection attribute".into())
                    })?;
                if expected_scheme == 3 && v3.is_none() {
                    return invalid("APK v2 stripping protection requires a v3 signature block");
                }
                if expected_scheme > 3 {
                    return unsupported(format!(
                        "APK v2 stripping protection requires unsupported signing scheme {expected_scheme}"
                    ));
                }
            }
        }
        schemes.push(check);
    }
    if let Some(value) = v3 {
        const ROTATION_MIN_SDK_VERSION_ATTR_ID: u32 = 0x559F_8B02;
        let check = verify_scheme_block(
            value,
            SchemeVersion::V3,
            data,
            block.start,
            block.end,
            eocd_position,
        )?;
        for (attr_id, attr_value) in &check.attributes {
            if *attr_id == ROTATION_MIN_SDK_VERSION_ATTR_ID {
                return unsupported(
                    "APK v3 rotation-min-sdk attribute requires unsupported v3.1 signature block",
                );
            }
            if *attr_id == STRIPPING_PROTECTION_ATTR_ID {
                let expected_scheme = <[u8; 4]>::try_from(attr_value.as_slice())
                    .map(u32::from_le_bytes)
                    .map_err(|_| {
                        SigError::Invalid("malformed APK v3 stripping protection attribute".into())
                    })?;
                if expected_scheme > 3 {
                    return unsupported(format!(
                        "APK v3 stripping protection requires unsupported signing scheme {expected_scheme}"
                    ));
                }
            }
        }
        schemes.push(check);
    }
    if schemes.len() > 1 {
        let first = &schemes[0];
        for scheme in &schemes[1..] {
            if scheme.signer_certificate != first.signer_certificate {
                return invalid("v2 and v3 signers have different certificates");
            }
        }
    }
    let mut algorithms: Vec<ApkSignatureAlgorithm> = Vec::new();
    for scheme in &schemes {
        for algorithm in &scheme.algorithms {
            if !algorithms.contains(algorithm) {
                algorithms.push(*algorithm);
            }
        }
    }
    let scheme = match schemes.len() {
        1 => schemes[0].scheme,
        2 => ApkSignatureScheme::V2AndV3,
        _ => unreachable!("at least one scheme block is required"),
    };
    let signer_certificate_sha256 = hex(&Sha256::digest(&schemes[0].signer_certificate));
    Ok(ApkSignatureStatus::Verified(VerifiedApkSignature {
        scheme,
        signer_certificate_sha256,
        algorithms,
    }))
}

fn verify_scheme_block(
    value: &[u8],
    version: SchemeVersion,
    data: &[u8],
    block_start: usize,
    cd_offset: usize,
    eocd_position: usize,
) -> SigResult<SchemeCheck> {
    let mut reader = Reader::new(value);
    let signers_seq = reader.u32_len()?.to_vec();
    if !reader.is_empty() {
        return invalid("scheme block value has trailing data");
    }
    let mut signer_reader = Reader::new(&signers_seq);
    let mut signer: Option<Signer> = None;
    while !signer_reader.is_empty() {
        if signer.is_some() {
            return unsupported("multiple signers are not supported");
        }
        let signer_bytes = signer_reader.u32_len()?.to_vec();
        signer = Some(parse_signer(&signer_bytes, version)?);
    }
    if signer.is_none() {
        return invalid("signing block has no signer");
    }
    let signer = signer.unwrap();
    verify_signer(&signer, data, block_start, cd_offset, eocd_position)?;
    Ok(SchemeCheck {
        scheme: match version {
            SchemeVersion::V2 => ApkSignatureScheme::V2,
            SchemeVersion::V3 => ApkSignatureScheme::V3,
        },
        signer_certificate: signer.certificates[0].clone(),
        attributes: signer.attributes,
        algorithms: signer.algorithms,
    })
}

fn parse_signer(bytes: &[u8], version: SchemeVersion) -> SigResult<Signer> {
    let mut reader = Reader::new(bytes);
    let signed_data = reader.u32_len()?.to_vec();
    let (min_sdk, max_sdk) = if version == SchemeVersion::V3 {
        let min = reader.u32()?;
        let max = reader.u32()?;
        (Some(min), Some(max))
    } else {
        (None, None)
    };
    let signatures_seq = reader.u32_len()?.to_vec();
    let public_key = reader.u32_len()?.to_vec();
    if !reader.is_empty() {
        return invalid("signer has trailing data");
    }
    if version == SchemeVersion::V3 && min_sdk.unwrap() > max_sdk.unwrap() {
        return invalid("v3 minSdk exceeds maxSdk");
    }
    let ParsedSignedData {
        digests,
        certificates,
        attributes,
        min_sdk: signed_min,
        max_sdk: signed_max,
    } = parse_signed_data(&signed_data, version)?;
    if version == SchemeVersion::V3
        && (min_sdk.unwrap() != signed_min.unwrap() || max_sdk.unwrap() != signed_max.unwrap())
    {
        return invalid("v3 signer minSdk/maxSdk disagree with signed data");
    }
    for digest in &digests {
        if ApkSignatureAlgorithm::from_id(digest.algorithm_id).is_none() {
            return unsupported(format!(
                "unsupported digest algorithm 0x{:04X}",
                digest.algorithm_id
            ));
        }
    }
    let signatures = parse_signature_seq(&signatures_seq)?;
    if signatures.is_empty() {
        return invalid("signer has no signatures");
    }
    if signatures.len() > MAX_SIGNATURE_COUNT {
        return invalid("too many signature records");
    }
    if digests.len() > MAX_DIGEST_COUNT {
        return invalid("too many digest records");
    }
    for signature in &signatures {
        if ApkSignatureAlgorithm::from_id(signature.algorithm_id).is_none() {
            return unsupported(format!(
                "unsupported signature algorithm 0x{:04X}",
                signature.algorithm_id
            ));
        }
        if signatures
            .iter()
            .filter(|other| other.algorithm_id == signature.algorithm_id)
            .count()
            > 1
        {
            return invalid("duplicate signature algorithm");
        }
        if digests
            .iter()
            .filter(|other| other.algorithm_id == signature.algorithm_id)
            .count()
            != 1
        {
            return invalid("signature algorithm has no matching content digest");
        }
    }
    for digest in &digests {
        if digests
            .iter()
            .filter(|other| other.algorithm_id == digest.algorithm_id)
            .count()
            > 1
        {
            return invalid("duplicate content digest algorithm");
        }
    }
    let mut algorithms: Vec<ApkSignatureAlgorithm> = Vec::new();
    for signature in &signatures {
        let algorithm = ApkSignatureAlgorithm::from_id(signature.algorithm_id).expect("checked");
        if !algorithms.contains(&algorithm) {
            algorithms.push(algorithm);
        }
    }
    Ok(Signer {
        signed_data,
        signatures,
        public_key,
        digests,
        certificates,
        attributes,
        algorithms,
    })
}

struct ParsedSignedData {
    digests: Vec<DigestRecord>,
    certificates: Vec<Vec<u8>>,
    attributes: Vec<(u32, Vec<u8>)>,
    min_sdk: Option<u32>,
    max_sdk: Option<u32>,
}

fn parse_signed_data(signed_data: &[u8], version: SchemeVersion) -> SigResult<ParsedSignedData> {
    let mut reader = Reader::new(signed_data);
    let digests_seq = reader.u32_len()?.to_vec();
    let certs_seq = reader.u32_len()?.to_vec();
    let (min_sdk, max_sdk, attrs_seq) = if version == SchemeVersion::V3 {
        let min = reader.u32()?;
        let max = reader.u32()?;
        let attrs_seq = reader.u32_len()?.to_vec();
        (Some(min), Some(max), attrs_seq)
    } else {
        (None, None, reader.u32_len()?.to_vec())
    };
    if !reader.is_empty() {
        // Google's `apksigner` appends a single 4-byte zero padding field
        // (`0x00000000`) to v2 `signed_data` for Android 7.0 verifier
        // compatibility. Any other trailing bytes in v2, or any trailing bytes
        // in v3, remain invalid and fail closed.
        if !(version == SchemeVersion::V2 && reader.remaining() == [0, 0, 0, 0]) {
            return invalid("signed data has trailing data");
        }
    }
    let digests = parse_digest_seq(&digests_seq)?;
    let certificates = parse_certificate_seq(&certs_seq)?;
    let attributes = parse_attribute_seq(&attrs_seq)?;
    Ok(ParsedSignedData {
        digests,
        certificates,
        attributes,
        min_sdk,
        max_sdk,
    })
}

fn parse_digest_seq(data: &[u8]) -> SigResult<Vec<DigestRecord>> {
    let mut reader = Reader::new(data);
    let mut out = Vec::new();
    while !reader.is_empty() {
        if out.len() >= MAX_DIGEST_COUNT {
            return invalid("too many digest records");
        }
        let record = reader.u32_len()?.to_vec();
        let mut record_reader = Reader::new(&record);
        let algorithm_id = record_reader.u32()?;
        let digest = record_reader.u32_len()?.to_vec();
        if !record_reader.is_empty() {
            return invalid("digest record has trailing data");
        }
        out.push(DigestRecord {
            algorithm_id,
            digest,
        });
    }
    Ok(out)
}

fn parse_signature_seq(data: &[u8]) -> SigResult<Vec<SignatureRecord>> {
    let mut reader = Reader::new(data);
    let mut out = Vec::new();
    while !reader.is_empty() {
        if out.len() >= MAX_SIGNATURE_COUNT {
            return invalid("too many signature records");
        }
        let record = reader.u32_len()?.to_vec();
        let mut record_reader = Reader::new(&record);
        let algorithm_id = record_reader.u32()?;
        let signature = record_reader.u32_len()?.to_vec();
        if !record_reader.is_empty() {
            return invalid("signature record has trailing data");
        }
        out.push(SignatureRecord {
            algorithm_id,
            signature,
        });
    }
    Ok(out)
}

fn parse_certificate_seq(data: &[u8]) -> SigResult<Vec<Vec<u8>>> {
    let mut reader = Reader::new(data);
    let mut out = Vec::new();
    while !reader.is_empty() {
        if out.len() >= MAX_CERT_COUNT {
            return invalid("too many certificates");
        }
        let certificate = reader.u32_len()?.to_vec();
        if certificate.is_empty() {
            return invalid("empty certificate");
        }
        if certificate.len() > MAX_CERT_BYTES {
            return invalid("certificate too large");
        }
        out.push(certificate);
    }
    if out.is_empty() {
        return invalid("signer has no certificates");
    }
    Ok(out)
}

fn parse_attribute_seq(data: &[u8]) -> SigResult<Vec<(u32, Vec<u8>)>> {
    let mut reader = Reader::new(data);
    let mut out = Vec::new();
    while !reader.is_empty() {
        if out.len() >= MAX_ATTRIBUTE_COUNT {
            return invalid("too many attributes");
        }
        let attribute = reader.u32_len()?;
        let mut attribute_reader = Reader::new(attribute);
        let id = attribute_reader.u32()?;
        // Per the Android APK Signature Scheme v2/v3 specification, each
        // attribute entry is `uint32 id` followed directly by `byte[len - 4] value`.
        let value = attribute_reader.remaining().to_vec();
        if id == PROOF_OF_ROTATION_ID {
            return unsupported("proof-of-rotation attributes are not supported");
        }
        out.push((id, value));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Strict pure-Rust ASN.1 DER X.509 v1/v2/v3 parser
// ---------------------------------------------------------------------------

mod der_x509 {
    use super::{MAX_CERT_BYTES, SigError, SigResult, invalid};

    const TAG_INTEGER: u8 = 0x02;
    const TAG_BIT_STRING: u8 = 0x03;
    const TAG_OID: u8 = 0x06;
    const TAG_UTC_TIME: u8 = 0x17;
    const TAG_GENERALIZED_TIME: u8 = 0x18;
    const TAG_SEQUENCE: u8 = 0x30;
    const TAG_CONTEXT_EXPLICIT_0: u8 = 0xA0;
    const TAG_CONTEXT_IMPLICIT_1: u8 = 0x81;
    const TAG_CONTEXT_IMPLICIT_2: u8 = 0x82;
    const TAG_CONTEXT_EXPLICIT_3: u8 = 0xA3;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum X509Version {
        V1,
        V2,
        V3,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct ParsedSpki<'a> {
        /// Full outer DER TLV bytes of `SubjectPublicKeyInfo`.
        pub(super) full_der: &'a [u8],
        /// Inner value bytes of `algorithm` (`AlgorithmIdentifier` SEQUENCE contents).
        pub(super) algorithm_inner: &'a [u8],
        /// Raw public key bytes from `subjectPublicKey` BIT STRING (`unused_bits == 0`).
        pub(super) public_key_bytes: &'a [u8],
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct ParsedCertificate<'a> {
        #[allow(dead_code)]
        pub(super) version: X509Version,
        pub(super) spki: ParsedSpki<'a>,
    }

    #[derive(Debug, Clone, Copy)]
    struct DerTlv<'a> {
        tag: u8,
        value: &'a [u8],
        full: &'a [u8],
    }

    struct DerReader<'a> {
        data: &'a [u8],
        pos: usize,
    }

    impl<'a> DerReader<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self { data, pos: 0 }
        }

        fn is_empty(&self) -> bool {
            self.pos >= self.data.len()
        }

        fn peek_tag(&self) -> Option<u8> {
            self.data.get(self.pos).copied()
        }

        fn expect_empty(&self, message: &str) -> SigResult<()> {
            if self.pos != self.data.len() {
                return invalid(message);
            }
            Ok(())
        }

        fn read_tlv(&mut self) -> SigResult<DerTlv<'a>> {
            let start = self.pos;
            let tag = *self
                .data
                .get(self.pos)
                .ok_or_else(|| SigError::Invalid("truncated DER tag".into()))?;
            self.pos += 1;
            if (tag & 0x1F) == 0x1F {
                return invalid("unsupported high-tag-number DER tag");
            }
            let len_first = *self
                .data
                .get(self.pos)
                .ok_or_else(|| SigError::Invalid("truncated DER length".into()))?;
            self.pos += 1;
            let len = if len_first < 0x80 {
                len_first as usize
            } else if len_first == 0x80 {
                return invalid("indefinite DER length is not allowed");
            } else {
                let num_octets = (len_first & 0x7F) as usize;
                if num_octets > 4 {
                    return invalid("DER length exceeds supported maximum");
                }
                let len_end = self
                    .pos
                    .checked_add(num_octets)
                    .ok_or_else(|| SigError::Invalid("DER length offset overflow".into()))?;
                if len_end > self.data.len() {
                    return invalid("truncated DER length");
                }
                let len_bytes = &self.data[self.pos..len_end];
                self.pos = len_end;
                if len_bytes[0] == 0x00 {
                    return invalid("non-canonical DER length with leading zero");
                }
                let mut decoded: usize = 0;
                for &byte in len_bytes {
                    decoded = (decoded << 8) | (byte as usize);
                }
                if decoded < 128 {
                    return invalid("non-canonical DER long-form length");
                }
                decoded
            };
            let value_start = self.pos;
            let value_end = value_start
                .checked_add(len)
                .ok_or_else(|| SigError::Invalid("DER value length overflow".into()))?;
            if value_end > self.data.len() {
                return invalid("truncated DER value");
            }
            self.pos = value_end;
            Ok(DerTlv {
                tag,
                value: &self.data[value_start..value_end],
                full: &self.data[start..value_end],
            })
        }

        fn expect_tag(&mut self, expected: u8) -> SigResult<DerTlv<'a>> {
            let tlv = self.read_tlv()?;
            if tlv.tag != expected {
                return invalid(format!(
                    "unexpected DER tag 0x{:02X} (expected 0x{:02X})",
                    tlv.tag, expected
                ));
            }
            Ok(tlv)
        }

        fn expect_bit_string_no_unused_bits(&mut self) -> SigResult<&'a [u8]> {
            let tlv = self.expect_tag(TAG_BIT_STRING)?;
            if tlv.value.is_empty() {
                return invalid("empty DER BIT STRING");
            }
            if tlv.value[0] != 0x00 {
                return invalid("DER BIT STRING has non-zero unused bits");
            }
            let payload = &tlv.value[1..];
            if payload.is_empty() {
                return invalid("DER BIT STRING has no payload bytes");
            }
            Ok(payload)
        }
    }

    fn validate_algorithm_identifier(alg_value: &[u8]) -> SigResult<()> {
        let mut reader = DerReader::new(alg_value);
        let oid = reader.expect_tag(TAG_OID)?;
        if oid.value.is_empty() {
            return invalid("empty AlgorithmIdentifier OID");
        }
        if !reader.is_empty() {
            let _params = reader.read_tlv()?;
            reader.expect_empty("trailing bytes in AlgorithmIdentifier")?;
        }
        Ok(())
    }

    fn validate_validity(validity_value: &[u8]) -> SigResult<()> {
        let mut reader = DerReader::new(validity_value);
        for _ in 0..2 {
            let time = reader.read_tlv()?;
            if (time.tag != TAG_UTC_TIME && time.tag != TAG_GENERALIZED_TIME)
                || time.value.is_empty()
            {
                return invalid("invalid X.509 Validity time encoding");
            }
        }
        reader.expect_empty("trailing bytes in X.509 Validity")?;
        Ok(())
    }

    fn validate_implicit_bit_string(value: &[u8]) -> SigResult<()> {
        if value.is_empty() {
            return invalid("empty X.509 UniqueIdentifier BIT STRING");
        }
        let unused_bits = value[0];
        if unused_bits > 7 {
            return invalid("invalid X.509 UniqueIdentifier BIT STRING unused bits");
        }
        if value.len() == 1 && unused_bits != 0 {
            return invalid("empty X.509 UniqueIdentifier BIT STRING with non-zero unused bits");
        }
        if unused_bits > 0 && (value[value.len() - 1] & ((1u8 << unused_bits) - 1)) != 0 {
            return invalid("non-zero padding bits in X.509 UniqueIdentifier BIT STRING");
        }
        Ok(())
    }

    fn parse_spki<'a>(spki_tlv: DerTlv<'a>) -> SigResult<ParsedSpki<'a>> {
        let mut reader = DerReader::new(spki_tlv.value);
        let alg_tlv = reader.expect_tag(TAG_SEQUENCE)?;
        validate_algorithm_identifier(alg_tlv.value)?;
        let public_key_bytes = reader.expect_bit_string_no_unused_bits()?;
        reader.expect_empty("trailing bytes in SubjectPublicKeyInfo")?;
        Ok(ParsedSpki {
            full_der: spki_tlv.full,
            algorithm_inner: alg_tlv.value,
            public_key_bytes,
        })
    }

    pub(super) fn parse_certificate(cert_der: &[u8]) -> SigResult<ParsedCertificate<'_>> {
        if cert_der.is_empty() {
            return invalid("empty certificate");
        }
        if cert_der.len() > MAX_CERT_BYTES {
            return invalid("certificate too large");
        }

        // Certificate ::= SEQUENCE { tbsCertificate, signatureAlgorithm, signatureValue }
        let mut outer = DerReader::new(cert_der);
        let cert_seq = outer.expect_tag(TAG_SEQUENCE)?;
        outer.expect_empty("trailing bytes after X.509 Certificate")?;

        let mut cert_reader = DerReader::new(cert_seq.value);
        let tbs_seq = cert_reader.expect_tag(TAG_SEQUENCE)?;
        let sig_alg_seq = cert_reader.expect_tag(TAG_SEQUENCE)?;
        validate_algorithm_identifier(sig_alg_seq.value)?;
        let _sig_value = cert_reader.expect_bit_string_no_unused_bits()?;
        cert_reader.expect_empty("trailing bytes in X.509 Certificate SEQUENCE")?;

        // TBSCertificate ::= SEQUENCE { ... }
        let mut tbs = DerReader::new(tbs_seq.value);
        let version = if tbs.peek_tag() == Some(TAG_CONTEXT_EXPLICIT_0) {
            let version_wrapper = tbs.expect_tag(TAG_CONTEXT_EXPLICIT_0)?;
            let mut ver_reader = DerReader::new(version_wrapper.value);
            let ver_int = ver_reader.expect_tag(TAG_INTEGER)?;
            ver_reader.expect_empty("trailing bytes in X.509 version wrapper")?;
            match ver_int.value {
                [0x00] => X509Version::V1,
                [0x01] => X509Version::V2,
                [0x02] => X509Version::V3,
                _ => return invalid("unsupported X.509 certificate version"),
            }
        } else {
            X509Version::V1
        };

        let serial = tbs.expect_tag(TAG_INTEGER)?;
        if serial.value.is_empty() {
            return invalid("empty X.509 serialNumber");
        }
        let tbs_sig_alg = tbs.expect_tag(TAG_SEQUENCE)?;
        validate_algorithm_identifier(tbs_sig_alg.value)?;
        let _issuer = tbs.expect_tag(TAG_SEQUENCE)?;
        let validity = tbs.expect_tag(TAG_SEQUENCE)?;
        validate_validity(validity.value)?;
        let _subject = tbs.expect_tag(TAG_SEQUENCE)?;
        let spki_tlv = tbs.expect_tag(TAG_SEQUENCE)?;
        let spki = parse_spki(spki_tlv)?;

        if tbs.peek_tag() == Some(TAG_CONTEXT_IMPLICIT_1) {
            if version == X509Version::V1 {
                return invalid("X.509 v1 certificate must not contain issuerUniqueID");
            }
            let issuer_uid = tbs.expect_tag(TAG_CONTEXT_IMPLICIT_1)?;
            validate_implicit_bit_string(issuer_uid.value)?;
        }
        if tbs.peek_tag() == Some(TAG_CONTEXT_IMPLICIT_2) {
            if version == X509Version::V1 {
                return invalid("X.509 v1 certificate must not contain subjectUniqueID");
            }
            let subject_uid = tbs.expect_tag(TAG_CONTEXT_IMPLICIT_2)?;
            validate_implicit_bit_string(subject_uid.value)?;
        }
        if tbs.peek_tag() == Some(TAG_CONTEXT_EXPLICIT_3) {
            if version != X509Version::V3 {
                return invalid("X.509 extensions are only permitted in v3 certificates");
            }
            let exts_wrapper = tbs.expect_tag(TAG_CONTEXT_EXPLICIT_3)?;
            let mut exts_reader = DerReader::new(exts_wrapper.value);
            let _exts_seq = exts_reader.expect_tag(TAG_SEQUENCE)?;
            exts_reader.expect_empty("trailing bytes in X.509 extensions wrapper")?;
        }
        tbs.expect_empty("trailing bytes in X.509 tbsCertificate")?;

        Ok(ParsedCertificate { version, spki })
    }
}

fn verify_signer(
    signer: &Signer,
    data: &[u8],
    block_start: usize,
    cd_offset: usize,
    eocd_position: usize,
) -> SigResult<()> {
    let mut parsed_certs = signer.certificates.iter().map(|certificate| {
        der_x509::parse_certificate(certificate.as_slice()).map_err(|error| match error {
            SigError::Invalid(message) => {
                SigError::Invalid(format!("failed to parse certificate: {message}"))
            }
            other => other,
        })
    });
    let first_cert = parsed_certs
        .next()
        .ok_or_else(|| SigError::Invalid("signer has no certificates".into()))??;
    for remaining in parsed_certs {
        remaining?;
    }
    if first_cert.spki.full_der != signer.public_key.as_slice() {
        return invalid("signer public key does not match the signer certificate");
    }
    if signer.signatures.is_empty() {
        return invalid("signer has no signatures");
    }
    for signature in &signer.signatures {
        let algorithm =
            ApkSignatureAlgorithm::from_id(signature.algorithm_id).ok_or_else(|| {
                SigError::Unsupported(format!(
                    "unsupported signature algorithm 0x{:04X}",
                    signature.algorithm_id
                ))
            })?;
        let verification_alg = algorithm.ring_algorithm(first_cert.spki.algorithm_inner)?;
        ring::signature::UnparsedPublicKey::new(verification_alg, first_cert.spki.public_key_bytes)
            .verify(&signer.signed_data, &signature.signature)
            .map_err(|_| SigError::Invalid("signature verification failed".into()))?;
        let digest_record = match signer
            .digests
            .iter()
            .find(|digest| digest.algorithm_id == signature.algorithm_id)
        {
            Some(digest) => digest,
            None => {
                return invalid("signature algorithm has no matching content digest");
            }
        };
        let expected = content_digest(data, block_start, cd_offset, eocd_position, algorithm)?;
        if expected != digest_record.digest {
            return invalid("APK content digest does not match the signed digest");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Content digest (chunked digest over the APK contents)
// ---------------------------------------------------------------------------

trait ChunkHash: Digest {
    fn new_hash() -> Self;
}

impl ChunkHash for Sha256 {
    fn new_hash() -> Self {
        Sha256::new()
    }
}

impl ChunkHash for Sha512 {
    fn new_hash() -> Self {
        Sha512::new()
    }
}

fn content_digest(
    data: &[u8],
    block_start: usize,
    cd_offset: usize,
    eocd_position: usize,
    algorithm: ApkSignatureAlgorithm,
) -> SigResult<Vec<u8>> {
    if block_start > cd_offset || cd_offset > eocd_position {
        return invalid("invalid signing block or ZIP layout bounds");
    }
    let eocd = data
        .get(eocd_position..)
        .ok_or_else(|| SigError::Invalid("EOCD read out of bounds".into()))?
        .to_vec();
    if eocd.len() < 22 {
        return invalid("EOCD record is truncated");
    }
    let mut eocd = eocd;
    // Section 3 replaces the central-directory offset with the
    // signing-block start.
    eocd[16..20].copy_from_slice(&(block_start as u32).to_le_bytes());
    let sections: [&[u8]; 3] = [&data[..block_start], &data[cd_offset..eocd_position], &eocd];
    if algorithm.uses_sha512() {
        Ok(chunked_digest::<Sha512>(sections))
    } else {
        Ok(chunked_digest::<Sha256>(sections))
    }
}

fn hash_chunk<D: ChunkHash>(chunk: &[u8]) -> Vec<u8> {
    let mut hasher = D::new_hash();
    hasher.update(&[0xA5][..]);
    hasher.update((chunk.len() as u32).to_le_bytes());
    hasher.update(chunk);
    hasher.finalize().to_vec()
}

fn chunked_digest<D: ChunkHash>(sections: [&[u8]; 3]) -> Vec<u8> {
    let mut chunk_hashes = Vec::new();
    for section in sections {
        let mut chunks = section.chunks_exact(CHUNK_SIZE);
        for chunk in &mut chunks {
            chunk_hashes.push(hash_chunk::<D>(chunk));
        }
        let remainder = chunks.remainder();
        if !remainder.is_empty() {
            chunk_hashes.push(hash_chunk::<D>(remainder));
        }
    }
    let mut hasher = D::new_hash();
    hasher.update(&[0x5A][..]);
    hasher.update((chunk_hashes.len() as u32).to_le_bytes());
    for chunk in &chunk_hashes {
        hasher.update(chunk.as_slice());
    }
    hasher.finalize().to_vec()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    #[test]
    fn sha256_chunk_digest_matches_independent_golden_vector() {
        // Golden value generated independently with Python hashlib and the
        // APK Signature Scheme v2/v3 chunked-digest formula. The first
        // section crosses a 1 MiB boundary; the next two sections are
        // separate and must not be concatenated into that chunk.
        let first: Vec<u8> = (0..=CHUNK_SIZE).map(|i| (i % 251) as u8).collect();
        let actual = chunked_digest::<Sha256>([&first, b"CD", b"EOCD"]);
        assert_eq!(
            hex(&actual),
            "27f7983f9da15ec859633afc158e4e7c8a596fd61db710c3f6955ef21335fa99"
        );
    }

    use super::*;
    use ring::rand::SystemRandom;

    const EOCD_SIG: u32 = 0x0605_4b50;

    const RSA_CERT: &[u8] = include_bytes!("../testdata/rsa-2048-cert.der");
    const RSA_KEY: &[u8] = include_bytes!("../testdata/rsa-2048-key.pk8");
    const EC_CERT: &[u8] = include_bytes!("../testdata/ec-p256-cert.der");
    const EC_KEY: &[u8] = include_bytes!("../testdata/ec-p256-key.pk8");

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Corrupt {
        None,
        BadSignature,
        BadPublicKey,
        BadCert,
    }

    // -- low-level writers -------------------------------------------------
    fn put_u16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put_u64(out: &mut Vec<u8>, value: u64) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put_len_prefixed(out: &mut Vec<u8>, data: &[u8]) {
        put_u32(out, data.len() as u32);
        out.extend_from_slice(data);
    }

    // -- fixtures ------------------------------------------------------------
    fn cert_spki(cert: &[u8]) -> Vec<u8> {
        let parsed = der_x509::parse_certificate(cert).expect("valid test certificate");
        parsed.spki.full_der.to_vec()
    }

    // -- fake unsigned APK layout --------------------------------------------
    fn unsigned_fake_apk() -> (Vec<u8>, usize, usize) {
        let prefix: Vec<u8> = b"PK-local-entry-payload".to_vec();
        let cd: Vec<u8> = b"CD-bytes".to_vec();
        let cd_offset = prefix.len();
        let eocd_pos = cd_offset + cd.len();
        let mut eocd = Vec::new();
        put_u32(&mut eocd, EOCD_SIG);
        put_u16(&mut eocd, 0);
        put_u16(&mut eocd, 0);
        put_u16(&mut eocd, 0);
        put_u16(&mut eocd, 0);
        put_u32(&mut eocd, cd.len() as u32);
        put_u32(&mut eocd, cd_offset as u32);
        put_u16(&mut eocd, 0);
        let mut apk = prefix;
        apk.extend_from_slice(&cd);
        apk.extend_from_slice(&eocd);
        (apk, cd_offset, eocd_pos)
    }

    // -- signing helpers -------------------------------------------------------
    fn sign_rsa(message: &[u8], algorithm: ApkSignatureAlgorithm) -> Vec<u8> {
        let key = ring::signature::RsaKeyPair::from_pkcs8(RSA_KEY).expect("RSA PKCS#8 key");
        let mut signature = vec![0u8; key.public().modulus_len()];
        let rng = SystemRandom::new();
        match algorithm {
            ApkSignatureAlgorithm::RsaPkcs1Sha256 => key.sign(
                &ring::signature::RSA_PKCS1_SHA256,
                &rng,
                message,
                &mut signature,
            ),
            ApkSignatureAlgorithm::RsaPkcs1Sha512 => key.sign(
                &ring::signature::RSA_PKCS1_SHA512,
                &rng,
                message,
                &mut signature,
            ),
            ApkSignatureAlgorithm::RsaPssSha256 => key.sign(
                &ring::signature::RSA_PSS_SHA256,
                &rng,
                message,
                &mut signature,
            ),
            ApkSignatureAlgorithm::RsaPssSha512 => key.sign(
                &ring::signature::RSA_PSS_SHA512,
                &rng,
                message,
                &mut signature,
            ),
            ApkSignatureAlgorithm::EcdsaP256Sha256 => unreachable!(),
        }
        .expect("RSA sign");
        signature
    }

    fn sign_ecdsa_p256(message: &[u8]) -> Vec<u8> {
        let rng = SystemRandom::new();
        let key = ring::signature::EcdsaKeyPair::from_pkcs8(
            &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            EC_KEY,
            &rng,
        )
        .expect("ECDSA P-256 PKCS#8 key");
        key.sign(&rng, message)
            .expect("ECDSA sign")
            .as_ref()
            .to_vec()
    }

    fn sign_message(algorithm: ApkSignatureAlgorithm, message: &[u8]) -> Vec<u8> {
        match algorithm {
            ApkSignatureAlgorithm::RsaPkcs1Sha256
            | ApkSignatureAlgorithm::RsaPkcs1Sha512
            | ApkSignatureAlgorithm::RsaPssSha256
            | ApkSignatureAlgorithm::RsaPssSha512 => sign_rsa(message, algorithm),
            ApkSignatureAlgorithm::EcdsaP256Sha256 => sign_ecdsa_p256(message),
        }
    }

    fn build_signed_data(
        algorithm: ApkSignatureAlgorithm,
        digest: &[u8],
        cert: &[u8],
        version: SchemeVersion,
    ) -> Vec<u8> {
        let mut digest_record = Vec::new();
        put_u32(&mut digest_record, algorithm.id());
        put_len_prefixed(&mut digest_record, digest);
        let mut digests_seq = Vec::new();
        put_len_prefixed(&mut digests_seq, &digest_record);

        let mut certs_seq = Vec::new();
        put_len_prefixed(&mut certs_seq, cert);

        let mut signed_data = Vec::new();
        put_len_prefixed(&mut signed_data, &digests_seq);
        put_len_prefixed(&mut signed_data, &certs_seq);
        if version == SchemeVersion::V3 {
            put_u32(&mut signed_data, 28);
            put_u32(&mut signed_data, 28);
        }
        let attrs_seq: Vec<u8> = Vec::new();
        put_len_prefixed(&mut signed_data, &attrs_seq);
        signed_data
    }

    fn build_signer(
        version: SchemeVersion,
        signed_data: &[u8],
        signatures: &[(u32, Vec<u8>)],
        public_key: &[u8],
    ) -> Vec<u8> {
        let mut signatures_seq = Vec::new();
        for (algorithm_id, signature) in signatures {
            let mut record = Vec::new();
            put_u32(&mut record, *algorithm_id);
            put_len_prefixed(&mut record, signature);
            put_len_prefixed(&mut signatures_seq, &record);
        }
        let mut signer = Vec::new();
        put_len_prefixed(&mut signer, signed_data);
        if version == SchemeVersion::V3 {
            put_u32(&mut signer, 28);
            put_u32(&mut signer, 28);
        }
        put_len_prefixed(&mut signer, &signatures_seq);
        put_len_prefixed(&mut signer, public_key);
        signer
    }

    fn build_scheme_value(_version: SchemeVersion, signer: &[u8]) -> Vec<u8> {
        let mut signers_seq = Vec::new();
        put_len_prefixed(&mut signers_seq, signer);
        let mut value = Vec::new();
        put_len_prefixed(&mut value, &signers_seq);
        value
    }

    fn build_signing_block(pairs: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, value) in pairs {
            // Pair encoding: u64 length (id u32 + value), then id, then value.
            put_u64(&mut body, (4 + value.len()) as u64);
            put_u32(&mut body, *id);
            body.extend_from_slice(value);
        }
        // Total block length = leading size (8) + body + trailing size (8) + magic (16).
        let total = body.len() + 8 + 8 + 16;
        let size = (total - 8) as u64;
        let mut out = Vec::new();
        put_u64(&mut out, size);
        out.extend_from_slice(&body);
        put_u64(&mut out, size);
        out.extend_from_slice(APK_SIG_BLOCK_MAGIC);
        out
    }

    fn insert_signing_block(apk: &[u8], block: &[u8]) -> Vec<u8> {
        let eocd_pos = apk.len() - 22;
        let cd = u32::from_le_bytes(apk[eocd_pos + 16..eocd_pos + 20].try_into().unwrap()) as usize;
        let mut out = Vec::with_capacity(apk.len() + block.len());
        out.extend_from_slice(&apk[..cd]);
        out.extend_from_slice(block);
        out.extend_from_slice(&apk[cd..]);
        let new_eocd = eocd_pos + block.len();
        let new_cd = cd + block.len();
        out[new_eocd + 16..new_eocd + 20].copy_from_slice(&(new_cd as u32).to_le_bytes());
        out
    }

    fn verify_apk_status(apk: &[u8]) -> ApkSignatureStatus {
        let eocd_pos = apk.len() - 22;
        let cd = u32::from_le_bytes(apk[eocd_pos + 16..eocd_pos + 20].try_into().unwrap()) as usize;
        verify_apk_signature(apk, cd, eocd_pos)
    }

    fn build_signed_apk(
        version: SchemeVersion,
        algorithm: ApkSignatureAlgorithm,
        corrupt: Corrupt,
    ) -> Vec<u8> {
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let cert = match algorithm {
            ApkSignatureAlgorithm::EcdsaP256Sha256 => EC_CERT,
            _ => RSA_CERT,
        };
        let cert_for_data = match corrupt {
            Corrupt::BadCert => b"not-a-cert".to_vec(),
            _ => cert.to_vec(),
        };
        let digest = content_digest(&apk, cd_offset, cd_offset, eocd_pos, algorithm)
            .expect("content digest");
        let signed_data = build_signed_data(algorithm, &digest, &cert_for_data, version);
        let mut signature = sign_message(algorithm, &signed_data);
        if corrupt == Corrupt::BadSignature && !signature.is_empty() {
            signature[0] ^= 0xFF;
        }
        let public_key = match corrupt {
            Corrupt::BadPublicKey => {
                cert_spki(if algorithm == ApkSignatureAlgorithm::EcdsaP256Sha256 {
                    RSA_CERT
                } else {
                    EC_CERT
                })
            }
            _ => cert_spki(cert),
        };
        let signer = build_signer(
            version,
            &signed_data,
            &[(algorithm.id(), signature)],
            &public_key,
        );
        let scheme_value = build_scheme_value(version, &signer);
        let block_id = match version {
            SchemeVersion::V2 => V2_BLOCK_ID,
            SchemeVersion::V3 => V3_BLOCK_ID,
        };
        let block = build_signing_block(&[(block_id, scheme_value)]);
        insert_signing_block(&apk, &block)
    }

    #[test]
    fn unsigned_fake_apk_reports_unsigned() {
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let status = verify_apk_signature(&apk, cd_offset, eocd_pos);
        assert!(matches!(status, ApkSignatureStatus::Unsigned));
    }

    #[test]
    fn v2_rsa_pkcs1_sha256_verifies() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            Corrupt::None,
        );
        let status = verify_apk_status(&apk);
        match &status {
            ApkSignatureStatus::Verified(details) => {
                assert_eq!(details.scheme, ApkSignatureScheme::V2);
                assert_eq!(
                    details.algorithms,
                    vec![ApkSignatureAlgorithm::RsaPkcs1Sha256]
                );
                assert_eq!(
                    details.signer_certificate_sha256,
                    hex(&Sha256::digest(RSA_CERT))
                );
                assert_eq!(details.signer_certificate_sha256.len(), 64);
            }
            other => panic!("expected Verified, got {other:?}"),
        }
    }

    #[test]
    fn v3_rsa_pss_sha256_verifies() {
        let apk = build_signed_apk(
            SchemeVersion::V3,
            ApkSignatureAlgorithm::RsaPssSha256,
            Corrupt::None,
        );
        let status = verify_apk_status(&apk);
        match &status {
            ApkSignatureStatus::Verified(details) => {
                assert_eq!(details.scheme, ApkSignatureScheme::V3);
                assert!(
                    details
                        .algorithms
                        .contains(&ApkSignatureAlgorithm::RsaPssSha256)
                );
            }
            other => panic!("expected Verified, got {other:?}"),
        }
    }

    #[test]
    fn v2_rsa_pkcs1_sha512_verifies() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha512,
            Corrupt::None,
        );
        let status = verify_apk_status(&apk);
        match &status {
            ApkSignatureStatus::Verified(details) => {
                assert!(
                    details
                        .algorithms
                        .contains(&ApkSignatureAlgorithm::RsaPkcs1Sha512)
                );
            }
            other => panic!("expected Verified, got {other:?}"),
        }
    }

    #[test]
    fn modified_content_fails_digest() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            Corrupt::None,
        );
        let mut modified = apk;
        modified[0] ^= 0xFF;
        let status = verify_apk_status(&modified);
        assert!(matches!(status, ApkSignatureStatus::Invalid(_)));
    }

    #[test]
    fn bad_signature_fails_verification() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            Corrupt::BadSignature,
        );
        let status = verify_apk_status(&apk);
        assert!(matches!(status, ApkSignatureStatus::Invalid(_)));
    }

    #[test]
    fn bad_public_key_fails() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            Corrupt::BadPublicKey,
        );
        let status = verify_apk_status(&apk);
        assert!(matches!(status, ApkSignatureStatus::Invalid(_)));
    }

    #[test]
    fn bad_certificate_fails() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            Corrupt::BadCert,
        );
        let status = verify_apk_status(&apk);
        assert!(matches!(status, ApkSignatureStatus::Invalid(_)));
    }

    #[test]
    fn truncated_signing_block_size_fails() {
        let apk = build_signed_apk(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            Corrupt::None,
        );
        let mut data = apk;
        let eocd_pos = data.len() - 22;
        let cd = u32::from_le_bytes(
            data[eocd_pos + 16..eocd_pos + 20]
                .try_into()
                .expect("cd offset"),
        ) as usize;
        let tail_pos = cd - 24;
        data[tail_pos..tail_pos + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        let status = verify_apk_status(&data);
        assert!(matches!(status, ApkSignatureStatus::Invalid(_)));
    }

    #[test]
    fn unsupported_signature_algorithm_fails_closed() {
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        // Build a v2 block whose only signature/digest algorithm is DSA (0x0301).
        let digest = content_digest(
            &apk,
            cd_offset,
            cd_offset,
            eocd_pos,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
        )
        .expect("digest");
        let algorithm_id = 0x0301u32;
        let mut digest_record = Vec::new();
        put_u32(&mut digest_record, algorithm_id);
        put_len_prefixed(&mut digest_record, &digest);
        let mut digests_seq = Vec::new();
        put_len_prefixed(&mut digests_seq, &digest_record);
        let mut certs_seq = Vec::new();
        put_len_prefixed(&mut certs_seq, RSA_CERT);
        let mut signed_data = Vec::new();
        put_len_prefixed(&mut signed_data, &digests_seq);
        put_len_prefixed(&mut signed_data, &certs_seq);
        let attrs_seq: Vec<u8> = Vec::new();
        put_len_prefixed(&mut signed_data, &attrs_seq);
        let signer = build_signer(
            SchemeVersion::V2,
            &signed_data,
            &[(algorithm_id, vec![0u8; 64])],
            &cert_spki(RSA_CERT),
        );
        let scheme_value = build_scheme_value(SchemeVersion::V2, &signer);
        let block = build_signing_block(&[(V2_BLOCK_ID, scheme_value)]);
        let signed = insert_signing_block(&apk, &block);
        let status = verify_apk_status(&signed);
        assert!(matches!(status, ApkSignatureStatus::Unsupported(_)));
    }

    #[test]
    fn multiple_signers_are_unsupported() {
        // Build a v2 block whose signers sequence contains two copies of the
        // same signer.
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let algorithm = ApkSignatureAlgorithm::RsaPkcs1Sha256;
        let digest =
            content_digest(&apk, cd_offset, cd_offset, eocd_pos, algorithm).expect("digest");
        let signed_data = build_signed_data(algorithm, &digest, RSA_CERT, SchemeVersion::V2);
        let signature = sign_message(algorithm, &signed_data);
        let signer = build_signer(
            SchemeVersion::V2,
            &signed_data,
            &[(algorithm.id(), signature)],
            &cert_spki(RSA_CERT),
        );
        let mut signers_seq = Vec::new();
        put_len_prefixed(&mut signers_seq, &signer);
        put_len_prefixed(&mut signers_seq, &signer);
        let mut value = Vec::new();
        put_len_prefixed(&mut value, &signers_seq);
        let block = build_signing_block(&[(V2_BLOCK_ID, value)]);
        let signed = insert_signing_block(&apk, &block);
        let status = verify_apk_status(&signed);
        assert!(matches!(status, ApkSignatureStatus::Unsupported(_)));
    }

    #[test]
    fn v31_block_is_unsupported() {
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let _ = (cd_offset, eocd_pos);
        let block = build_signing_block(&[(V31_BLOCK_ID, Vec::new())]);
        let signed = insert_signing_block(&apk, &block);
        let status = verify_apk_status(&signed);
        assert!(matches!(status, ApkSignatureStatus::Unsupported(_)));
    }

    #[test]
    fn verity_padding_zero_block_is_accepted_and_nonzero_is_rejected() {
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let algorithm = ApkSignatureAlgorithm::RsaPkcs1Sha256;
        let digest =
            content_digest(&apk, cd_offset, cd_offset, eocd_pos, algorithm).expect("digest");
        let signed_data = build_signed_data(algorithm, &digest, RSA_CERT, SchemeVersion::V2);
        let signature = sign_message(algorithm, &signed_data);
        let signer = build_signer(
            SchemeVersion::V2,
            &signed_data,
            &[(algorithm.id(), signature)],
            &cert_spki(RSA_CERT),
        );
        let scheme_value = build_scheme_value(SchemeVersion::V2, &signer);

        let padded_block = build_signing_block(&[
            (V2_BLOCK_ID, scheme_value.clone()),
            (VERITY_PADDING_BLOCK_ID, vec![0u8; 32]),
        ]);
        let padded_apk = insert_signing_block(&apk, &padded_block);
        assert!(matches!(
            verify_apk_status(&padded_apk),
            ApkSignatureStatus::Verified(_)
        ));

        let bad_padded_block = build_signing_block(&[
            (V2_BLOCK_ID, scheme_value),
            (VERITY_PADDING_BLOCK_ID, vec![0u8, 1u8, 0u8]),
        ]);
        let bad_padded_apk = insert_signing_block(&apk, &bad_padded_block);
        assert!(matches!(
            verify_apk_status(&bad_padded_apk),
            ApkSignatureStatus::Invalid(_)
        ));
    }

    // -- DER X.509 test helpers ---------------------------------------------

    fn der_encode_len(len: usize) -> Vec<u8> {
        if len < 128 {
            vec![len as u8]
        } else if len <= 0xFF {
            vec![0x81, len as u8]
        } else if len <= 0xFFFF {
            vec![0x82, (len >> 8) as u8, len as u8]
        } else {
            vec![0x83, (len >> 16) as u8, (len >> 8) as u8, len as u8]
        }
    }

    fn der_tlv(tag: u8, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + 4 + value.len());
        out.push(tag);
        out.extend_from_slice(&der_encode_len(value.len()));
        out.extend_from_slice(value);
        out
    }

    fn der_seq(value: &[u8]) -> Vec<u8> {
        der_tlv(0x30, value)
    }

    fn der_bit_string(unused_bits: u8, payload: &[u8]) -> Vec<u8> {
        let mut value = Vec::with_capacity(1 + payload.len());
        value.push(unused_bits);
        value.extend_from_slice(payload);
        der_tlv(0x03, &value)
    }

    fn build_synthetic_cert(
        version_tlv: Option<&[u8]>,
        spki_der: &[u8],
        tbs_optional_tail: &[u8],
        sig_unused_bits: u8,
    ) -> Vec<u8> {
        let mut tbs = Vec::new();
        if let Some(version) = version_tlv {
            tbs.extend_from_slice(version);
        }
        tbs.extend_from_slice(&der_tlv(0x02, &[0x01])); // serialNumber
        tbs.extend_from_slice(&der_seq(alg_id::RSA_PKCS1_SHA256.as_ref())); // signature
        tbs.extend_from_slice(&der_seq(&[])); // issuer
        let mut validity = Vec::new();
        validity.extend_from_slice(&der_tlv(0x17, b"240101000000Z"));
        validity.extend_from_slice(&der_tlv(0x17, b"490101000000Z"));
        tbs.extend_from_slice(&der_seq(&validity)); // validity
        tbs.extend_from_slice(&der_seq(&[])); // subject
        tbs.extend_from_slice(spki_der); // subjectPublicKeyInfo
        tbs.extend_from_slice(tbs_optional_tail);

        let mut cert_body = Vec::new();
        cert_body.extend_from_slice(&der_seq(&tbs));
        cert_body.extend_from_slice(&der_seq(alg_id::RSA_PKCS1_SHA256.as_ref()));
        cert_body.extend_from_slice(&der_bit_string(sig_unused_bits, &[0xAB; 32]));
        der_seq(&cert_body)
    }

    fn build_signed_apk_with_certs(
        version: SchemeVersion,
        algorithm: ApkSignatureAlgorithm,
        certs: &[Vec<u8>],
        public_key: &[u8],
        tamper_sig: bool,
    ) -> Vec<u8> {
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let digest = content_digest(&apk, cd_offset, cd_offset, eocd_pos, algorithm)
            .expect("content digest");

        let mut digest_record = Vec::new();
        put_u32(&mut digest_record, algorithm.id());
        put_len_prefixed(&mut digest_record, &digest);
        let mut digests_seq = Vec::new();
        put_len_prefixed(&mut digests_seq, &digest_record);

        let mut certs_seq = Vec::new();
        for cert in certs {
            put_len_prefixed(&mut certs_seq, cert);
        }

        let mut signed_data = Vec::new();
        put_len_prefixed(&mut signed_data, &digests_seq);
        put_len_prefixed(&mut signed_data, &certs_seq);
        if version == SchemeVersion::V3 {
            put_u32(&mut signed_data, 28);
            put_u32(&mut signed_data, 28);
        }
        put_len_prefixed(&mut signed_data, &[]);

        let mut signature = sign_message(algorithm, &signed_data);
        if tamper_sig && !signature.is_empty() {
            signature[0] ^= 0xFF;
        }
        let signer = build_signer(
            version,
            &signed_data,
            &[(algorithm.id(), signature)],
            public_key,
        );
        let scheme_value = build_scheme_value(version, &signer);
        let block_id = match version {
            SchemeVersion::V2 => V2_BLOCK_ID,
            SchemeVersion::V3 => V3_BLOCK_ID,
        };
        let block = build_signing_block(&[(block_id, scheme_value)]);
        insert_signing_block(&apk, &block)
    }

    #[test]
    fn der_x509_parses_v1_omitted_v1_explicit_v2_and_v3_certificates() {
        let rsa_spki = cert_spki(RSA_CERT);

        // v1 (version omitted)
        let v1_omitted = build_synthetic_cert(None, &rsa_spki, &[], 0);
        let parsed = der_x509::parse_certificate(&v1_omitted).expect("v1 omitted");
        assert_eq!(parsed.version, der_x509::X509Version::V1);
        assert_eq!(parsed.spki.full_der, rsa_spki.as_slice());
        assert_eq!(parsed.spki.algorithm_inner, alg_id::RSA_ENCRYPTION.as_ref());

        // v1 (version explicit 0x00)
        let ver_v1 = der_tlv(0xA0, &der_tlv(0x02, &[0x00]));
        let v1_explicit = build_synthetic_cert(Some(&ver_v1), &rsa_spki, &[], 0);
        let parsed = der_x509::parse_certificate(&v1_explicit).expect("v1 explicit");
        assert_eq!(parsed.version, der_x509::X509Version::V1);
        assert_eq!(parsed.spki.full_der, rsa_spki.as_slice());

        // v2 (version 0x01) with [1] issuerUniqueID and [2] subjectUniqueID
        let ver_v2 = der_tlv(0xA0, &der_tlv(0x02, &[0x01]));
        let mut v2_tail = Vec::new();
        v2_tail.extend_from_slice(&der_tlv(0x81, &[0x00, 0x01, 0x02]));
        v2_tail.extend_from_slice(&der_tlv(0x82, &[0x01, 0xFE]));
        let v2_cert = build_synthetic_cert(Some(&ver_v2), &rsa_spki, &v2_tail, 0);
        let parsed = der_x509::parse_certificate(&v2_cert).expect("v2 with unique IDs");
        assert_eq!(parsed.version, der_x509::X509Version::V2);
        assert_eq!(parsed.spki.full_der, rsa_spki.as_slice());

        // v3 (version 0x02) with [1], [2], and [3] extensions
        let ver_v3 = der_tlv(0xA0, &der_tlv(0x02, &[0x02]));
        let mut v3_tail = v2_tail;
        v3_tail.extend_from_slice(&der_tlv(0xA3, &der_seq(&[])));
        let v3_cert = build_synthetic_cert(Some(&ver_v3), &rsa_spki, &v3_tail, 0);
        let parsed = der_x509::parse_certificate(&v3_cert).expect("v3 with extensions");
        assert_eq!(parsed.version, der_x509::X509Version::V3);
        assert_eq!(parsed.spki.full_der, rsa_spki.as_slice());

        // Real DER fixtures parse cleanly as v3
        assert_eq!(
            der_x509::parse_certificate(RSA_CERT)
                .expect("RSA fixture")
                .version,
            der_x509::X509Version::V3
        );
        assert_eq!(
            der_x509::parse_certificate(EC_CERT)
                .expect("EC fixture")
                .version,
            der_x509::X509Version::V3
        );
    }

    #[test]
    fn v1_and_v2_certificates_verify_end_to_end_with_rsa_and_ecdsa() {
        let rsa_spki = cert_spki(RSA_CERT);
        let ec_spki = cert_spki(EC_CERT);

        // X.509 v1 (omitted version) with RSA-PKCS1-SHA256
        let v1_omitted = build_synthetic_cert(None, &rsa_spki, &[], 0);
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            std::slice::from_ref(&v1_omitted),
            &rsa_spki,
            false,
        );
        match verify_apk_status(&apk) {
            ApkSignatureStatus::Verified(details) => {
                assert_eq!(details.scheme, ApkSignatureScheme::V2);
                assert_eq!(
                    details.signer_certificate_sha256,
                    hex(&Sha256::digest(&v1_omitted))
                );
            }
            other => panic!("expected Verified for X.509 v1 omitted cert, got {other:?}"),
        }

        // X.509 v1 (explicit 0x00) with RSA-PSS-SHA512 in v3
        let ver_v1 = der_tlv(0xA0, &der_tlv(0x02, &[0x00]));
        let v1_explicit = build_synthetic_cert(Some(&ver_v1), &rsa_spki, &[], 0);
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V3,
            ApkSignatureAlgorithm::RsaPssSha512,
            &[v1_explicit],
            &rsa_spki,
            false,
        );
        assert!(matches!(
            verify_apk_status(&apk),
            ApkSignatureStatus::Verified(_)
        ));

        // X.509 v2 with ECDSA P-256 SHA-256
        let ver_v2 = der_tlv(0xA0, &der_tlv(0x02, &[0x01]));
        let v2_ec = build_synthetic_cert(Some(&ver_v2), &ec_spki, &der_tlv(0x81, &[0x00, 0xAA]), 0);
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::EcdsaP256Sha256,
            &[v2_ec],
            &ec_spki,
            false,
        );
        assert!(matches!(
            verify_apk_status(&apk),
            ApkSignatureStatus::Verified(_)
        ));
    }

    #[test]
    fn der_x509_rejects_malformed_lengths_versions_trailing_bytes_and_bit_strings() {
        let rsa_spki = cert_spki(RSA_CERT);

        // Indefinite length (0x80)
        let indef = vec![0x30, 0x80, 0x00, 0x00];
        assert!(matches!(
            der_x509::parse_certificate(&indef),
            Err(SigError::Invalid(msg)) if msg.contains("indefinite")
        ));

        // Non-canonical long-form length for < 128 bytes (0x81 0x01)
        let non_canon_short = vec![0x30, 0x81, 0x01, 0x00];
        assert!(matches!(
            der_x509::parse_certificate(&non_canon_short),
            Err(SigError::Invalid(msg)) if msg.contains("non-canonical")
        ));

        // Non-canonical multi-byte length with leading zero (0x82 0x00 0x80)
        let mut leading_zero = vec![0x30, 0x82, 0x00, 0x80];
        leading_zero.resize(4 + 0x80, 0x00);
        assert!(matches!(
            der_x509::parse_certificate(&leading_zero),
            Err(SigError::Invalid(msg)) if msg.contains("leading zero")
        ));

        // Truncated length and truncated value
        assert!(matches!(
            der_x509::parse_certificate(&[0x30, 0x82, 0x01]),
            Err(SigError::Invalid(_))
        ));
        assert!(matches!(
            der_x509::parse_certificate(&[0x30, 0x10, 0x02, 0x01, 0x01]),
            Err(SigError::Invalid(_))
        ));

        // Invalid version v4 (0x03) and non-minimal version ([0x00, 0x02])
        let ver_v4 = der_tlv(0xA0, &der_tlv(0x02, &[0x03]));
        let v4_cert = build_synthetic_cert(Some(&ver_v4), &rsa_spki, &[], 0);
        assert!(matches!(
            der_x509::parse_certificate(&v4_cert),
            Err(SigError::Invalid(msg)) if msg.contains("unsupported X.509 certificate version")
        ));
        let ver_non_minimal = der_tlv(0xA0, &der_tlv(0x02, &[0x00, 0x02]));
        let non_min_cert = build_synthetic_cert(Some(&ver_non_minimal), &rsa_spki, &[], 0);
        assert!(matches!(
            der_x509::parse_certificate(&non_min_cert),
            Err(SigError::Invalid(msg)) if msg.contains("unsupported X.509 certificate version")
        ));

        // Trailing garbage after outer Certificate
        let mut trailing_outer = build_synthetic_cert(None, &rsa_spki, &[], 0);
        trailing_outer.push(0x00);
        assert!(matches!(
            der_x509::parse_certificate(&trailing_outer),
            Err(SigError::Invalid(msg)) if msg.contains("trailing")
        ));

        // Trailing garbage inside tbsCertificate
        let trailing_tbs = build_synthetic_cert(None, &rsa_spki, &[0x05, 0x00], 0);
        assert!(matches!(
            der_x509::parse_certificate(&trailing_tbs),
            Err(SigError::Invalid(msg)) if msg.contains("trailing")
        ));

        // Trailing garbage inside [0] version wrapper
        let mut ver_trailing_val = der_tlv(0x02, &[0x02]);
        ver_trailing_val.extend_from_slice(&[0x05, 0x00]);
        let ver_trailing = der_tlv(0xA0, &ver_trailing_val);
        let ver_trailing_cert = build_synthetic_cert(Some(&ver_trailing), &rsa_spki, &[], 0);
        assert!(matches!(
            der_x509::parse_certificate(&ver_trailing_cert),
            Err(SigError::Invalid(msg)) if msg.contains("trailing")
        ));

        // Non-zero BIT STRING unused bits in signatureValue
        let bad_sig_bits = build_synthetic_cert(None, &rsa_spki, &[], 1);
        assert!(matches!(
            der_x509::parse_certificate(&bad_sig_bits),
            Err(SigError::Invalid(msg)) if msg.contains("unused bits")
        ));

        // Non-zero BIT STRING unused bits in subjectPublicKey
        let mut bad_spki_body = der_seq(alg_id::RSA_ENCRYPTION.as_ref());
        bad_spki_body.extend_from_slice(&der_bit_string(3, &[0x01, 0x02, 0x03]));
        let bad_spki_cert = build_synthetic_cert(None, &der_seq(&bad_spki_body), &[], 0);
        assert!(matches!(
            der_x509::parse_certificate(&bad_spki_cert),
            Err(SigError::Invalid(msg)) if msg.contains("unused bits")
        ));

        // Trailing bytes inside SubjectPublicKeyInfo
        let mut trailing_spki_body = der_seq(alg_id::RSA_ENCRYPTION.as_ref());
        trailing_spki_body.extend_from_slice(&der_bit_string(0, &[0x01, 0x02, 0x03]));
        trailing_spki_body.extend_from_slice(&[0x05, 0x00]);
        let trailing_spki_cert = build_synthetic_cert(None, &der_seq(&trailing_spki_body), &[], 0);
        assert!(matches!(
            der_x509::parse_certificate(&trailing_spki_cert),
            Err(SigError::Invalid(msg)) if msg.contains("trailing")
        ));

        // Version-gated field violations: v1 with [1], v1 with [3], v2 with [3], out-of-order [2] then [1]
        let v1_with_uid = build_synthetic_cert(None, &rsa_spki, &der_tlv(0x81, &[0x00, 0x01]), 0);
        assert!(matches!(
            der_x509::parse_certificate(&v1_with_uid),
            Err(SigError::Invalid(_))
        ));
        let v1_with_ext = build_synthetic_cert(None, &rsa_spki, &der_tlv(0xA3, &der_seq(&[])), 0);
        assert!(matches!(
            der_x509::parse_certificate(&v1_with_ext),
            Err(SigError::Invalid(_))
        ));
        let ver_v2 = der_tlv(0xA0, &der_tlv(0x02, &[0x01]));
        let v2_with_ext =
            build_synthetic_cert(Some(&ver_v2), &rsa_spki, &der_tlv(0xA3, &der_seq(&[])), 0);
        assert!(matches!(
            der_x509::parse_certificate(&v2_with_ext),
            Err(SigError::Invalid(_))
        ));
        let mut out_of_order = der_tlv(0x82, &[0x00, 0x01]);
        out_of_order.extend_from_slice(&der_tlv(0x81, &[0x00, 0x02]));
        let v2_bad_order = build_synthetic_cert(Some(&ver_v2), &rsa_spki, &out_of_order, 0);
        assert!(matches!(
            der_x509::parse_certificate(&v2_bad_order),
            Err(SigError::Invalid(_))
        ));

        // Certificate exceeding MAX_CERT_BYTES
        let oversized = vec![0x30; MAX_CERT_BYTES + 1];
        assert!(matches!(
            der_x509::parse_certificate(&oversized),
            Err(SigError::Invalid(msg)) if msg.contains("too large")
        ));
    }

    #[test]
    fn v1_cert_rejects_spki_mismatch_tampered_sig_key_alg_mismatch_and_bad_secondary_cert() {
        let rsa_spki = cert_spki(RSA_CERT);
        let ec_spki = cert_spki(EC_CERT);
        let v1_rsa = build_synthetic_cert(None, &rsa_spki, &[], 0);

        // SPKI mismatch
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            std::slice::from_ref(&v1_rsa),
            &ec_spki,
            false,
        );
        assert!(matches!(
            verify_apk_status(&apk),
            ApkSignatureStatus::Invalid(_)
        ));

        // Tampered signature
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            std::slice::from_ref(&v1_rsa),
            &rsa_spki,
            true,
        );
        assert!(matches!(
            verify_apk_status(&apk),
            ApkSignatureStatus::Invalid(_)
        ));

        // Key algorithm vs signature algorithm mismatch (EC cert/SPKI with RSA signature alg)
        let v1_ec = build_synthetic_cert(None, &ec_spki, &[], 0);
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            &[v1_ec],
            &ec_spki,
            false,
        );
        assert!(matches!(
            verify_apk_status(&apk),
            ApkSignatureStatus::Invalid(_)
        ));

        // Valid primary cert + malformed secondary cert must fail closed
        let apk = build_signed_apk_with_certs(
            SchemeVersion::V2,
            ApkSignatureAlgorithm::RsaPkcs1Sha256,
            &[v1_rsa, b"corrupt-secondary-cert".to_vec()],
            &rsa_spki,
            false,
        );
        assert!(matches!(
            verify_apk_status(&apk),
            ApkSignatureStatus::Invalid(_)
        ));
    }

    #[test]
    fn ring_algorithm_maps_supported_algorithms_and_rejects_mismatches() {
        assert!(
            ApkSignatureAlgorithm::RsaPssSha256
                .ring_algorithm(alg_id::RSA_ENCRYPTION.as_ref())
                .is_ok()
        );
        assert!(
            ApkSignatureAlgorithm::RsaPssSha512
                .ring_algorithm(alg_id::RSA_ENCRYPTION.as_ref())
                .is_ok()
        );
        assert!(
            ApkSignatureAlgorithm::RsaPkcs1Sha256
                .ring_algorithm(alg_id::RSA_ENCRYPTION.as_ref())
                .is_ok()
        );
        assert!(
            ApkSignatureAlgorithm::RsaPkcs1Sha512
                .ring_algorithm(alg_id::RSA_ENCRYPTION.as_ref())
                .is_ok()
        );
        assert!(
            ApkSignatureAlgorithm::EcdsaP256Sha256
                .ring_algorithm(alg_id::ECDSA_P256.as_ref())
                .is_ok()
        );
        assert!(
            ApkSignatureAlgorithm::EcdsaP256Sha256
                .ring_algorithm(alg_id::ECDSA_P384.as_ref())
                .is_ok()
        );

        // Mismatched / unsupported combinations fail closed
        assert!(
            ApkSignatureAlgorithm::RsaPkcs1Sha256
                .ring_algorithm(alg_id::ECDSA_P256.as_ref())
                .is_err()
        );
        assert!(
            ApkSignatureAlgorithm::EcdsaP256Sha256
                .ring_algorithm(alg_id::RSA_ENCRYPTION.as_ref())
                .is_err()
        );
        assert!(
            ApkSignatureAlgorithm::EcdsaP256Sha256
                .ring_algorithm(alg_id::ECDSA_P521.as_ref())
                .is_err()
        );
        assert!(
            ApkSignatureAlgorithm::EcdsaP256Sha256
                .ring_algorithm(alg_id::ED25519.as_ref())
                .is_err()
        );
    }

    #[test]
    fn optional_non_signature_signing_block_ids_are_ignored_and_nonzero_padding_fails() {
        const AGP_DEPENDENCY_INFO_ID: u32 = 0x504B_4453;
        const SOURCE_STAMP_V1_ID: u32 = 0x2B09_189E;
        const SOURCE_STAMP_V2_ID: u32 = 0x6DFF_800D;
        const FROSTING_ID: u32 = 0x2146_444E;

        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let algorithm = ApkSignatureAlgorithm::RsaPkcs1Sha256;
        let digest =
            content_digest(&apk, cd_offset, cd_offset, eocd_pos, algorithm).expect("digest");
        let signed_data = build_signed_data(algorithm, &digest, RSA_CERT, SchemeVersion::V2);
        let signature = sign_message(algorithm, &signed_data);
        let signer = build_signer(
            SchemeVersion::V2,
            &signed_data,
            &[(algorithm.id(), signature)],
            &cert_spki(RSA_CERT),
        );
        let scheme_value = build_scheme_value(SchemeVersion::V2, &signer);

        // Valid v2 signature alongside optional metadata blocks + zero verity padding verifies.
        let block_with_metadata = build_signing_block(&[
            (V2_BLOCK_ID, scheme_value.clone()),
            (AGP_DEPENDENCY_INFO_ID, vec![0xDE, 0xAD, 0xBE, 0xEF]),
            (SOURCE_STAMP_V1_ID, vec![0x01, 0x02]),
            (SOURCE_STAMP_V2_ID, vec![0x03, 0x04, 0x05]),
            (FROSTING_ID, vec![0xFF]),
            (VERITY_PADDING_BLOCK_ID, vec![0u8; 16]),
        ]);
        let signed_with_metadata = insert_signing_block(&apk, &block_with_metadata);
        assert!(matches!(
            verify_apk_status(&signed_with_metadata),
            ApkSignatureStatus::Verified(_)
        ));

        // Non-zero verity padding still fails closed even when optional metadata is present.
        let block_bad_padding = build_signing_block(&[
            (V2_BLOCK_ID, scheme_value.clone()),
            (AGP_DEPENDENCY_INFO_ID, vec![0x01, 0x02]),
            (VERITY_PADDING_BLOCK_ID, vec![0u8, 0x02, 0u8]),
        ]);
        let bad_padding_apk = insert_signing_block(&apk, &block_bad_padding);
        assert!(matches!(
            verify_apk_status(&bad_padding_apk),
            ApkSignatureStatus::Invalid(_)
        ));

        // v3.1 block still fails closed as Unsupported even alongside valid v2.
        let block_with_v31 =
            build_signing_block(&[(V2_BLOCK_ID, scheme_value), (V31_BLOCK_ID, vec![0x00])]);
        let v31_apk = insert_signing_block(&apk, &block_with_v31);
        assert!(matches!(
            verify_apk_status(&v31_apk),
            ApkSignatureStatus::Unsupported(_)
        ));

        // Signing block with ONLY optional metadata IDs (no v2/v3) still fails closed as Unsupported.
        let metadata_only_block = build_signing_block(&[(AGP_DEPENDENCY_INFO_ID, vec![1, 2, 3])]);
        let metadata_only_apk = insert_signing_block(&apk, &metadata_only_block);
        assert!(matches!(
            verify_apk_status(&metadata_only_apk),
            ApkSignatureStatus::Unsupported(_)
        ));
    }

    #[test]
    fn signing_block_pair_u64_max_length_fails_closed_without_panic() {
        let (apk, _cd_offset, _eocd_pos) = unsigned_fake_apk();
        // Construct a syntactically sized APK Signing Block whose first pair declares len = u64::MAX.
        let mut pair = Vec::new();
        pair.extend_from_slice(&u64::MAX.to_le_bytes());
        pair.extend_from_slice(&V2_BLOCK_ID.to_le_bytes());
        pair.extend_from_slice(&[0u8; 4]);
        let size_field = (pair.len() + 24) as u64;
        let mut block = Vec::new();
        block.extend_from_slice(&size_field.to_le_bytes());
        block.extend_from_slice(&pair);
        block.extend_from_slice(&size_field.to_le_bytes());
        block.extend_from_slice(APK_SIG_BLOCK_MAGIC);
        let crafted = insert_signing_block(&apk, &block);
        assert!(matches!(
            verify_apk_status(&crafted),
            ApkSignatureStatus::Invalid(_)
        ));
    }

    #[test]
    fn v3_rotation_min_sdk_stripping_protection_attr_fails_closed() {
        const ROTATION_MIN_SDK_VERSION_ATTR_ID: u32 = 0x559F_8B02;
        let (apk, cd_offset, eocd_pos) = unsigned_fake_apk();
        let algorithm = ApkSignatureAlgorithm::RsaPkcs1Sha256;
        let digest =
            content_digest(&apk, cd_offset, cd_offset, eocd_pos, algorithm).expect("digest");
        let mut digest_record = Vec::new();
        put_u32(&mut digest_record, algorithm.id());
        put_len_prefixed(&mut digest_record, &digest);
        let mut digests_seq = Vec::new();
        put_len_prefixed(&mut digests_seq, &digest_record);
        let mut certs_seq = Vec::new();
        put_len_prefixed(&mut certs_seq, RSA_CERT);
        let mut attr_entry = Vec::new();
        put_u32(&mut attr_entry, ROTATION_MIN_SDK_VERSION_ATTR_ID);
        attr_entry.extend_from_slice(&33u32.to_le_bytes());
        let mut attrs_seq = Vec::new();
        put_len_prefixed(&mut attrs_seq, &attr_entry);
        let mut signed_data = Vec::new();
        put_len_prefixed(&mut signed_data, &digests_seq);
        put_len_prefixed(&mut signed_data, &certs_seq);
        put_u32(&mut signed_data, 28);
        put_u32(&mut signed_data, 28);
        put_len_prefixed(&mut signed_data, &attrs_seq);
        let signature = sign_message(algorithm, &signed_data);
        let signer = build_signer(
            SchemeVersion::V3,
            &signed_data,
            &[(algorithm.id(), signature)],
            &cert_spki(RSA_CERT),
        );
        let scheme_value = build_scheme_value(SchemeVersion::V3, &signer);
        let block = build_signing_block(&[(V3_BLOCK_ID, scheme_value)]);
        let signed = insert_signing_block(&apk, &block);
        assert!(matches!(
            verify_apk_status(&signed),
            ApkSignatureStatus::Unsupported(_)
        ));
    }
}
