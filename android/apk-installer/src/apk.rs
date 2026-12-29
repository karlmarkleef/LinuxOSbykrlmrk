//! Bounded APK (Android package) inspection primitives.
//!
//! The inspector validates the ZIP container structurally and parses the
//! binary `AndroidManifest.xml` with explicit size and work bounds. It is a
//! *metadata* inspector: [`ApkInfo::valid_apk`] means "the archive structure
//! and manifest are well formed", never "the APK is signed by a trusted
//! party". APK signature verification is a separate trust boundary
//! (see `crate::signature`); the inspection result exposes its status
//! through [`ApkInfo::signature`].
//!
//! Design rules:
//!
//! * Every offset and length is bounds-checked; malformed or truncated input
//!   returns [`std::io::Error`] instead of panicking or guessing.
//! * Absent manifest fields stay [`None`] / empty. They are never filled with
//!   fabricated defaults.
//! * A field with the wrong binary type is an error, not silently ignored;
//!   unresolved resource references are reported as absent because their
//!   value genuinely is not present in the APK.
//! * The only entry whose payload is decompressed is `AndroidManifest.xml`,
//!   capped at [`MAX_MANIFEST_BYTES`]. Other entries are checked for
//!   structural consistency (local header, declared sizes, CRC declaration)
//!   but their payloads are not inflated.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::Path;

/// Bound the whole input to keep memory use predictable on LEOS hosts.
pub const MAX_APK_BYTES: usize = 512 * 1024 * 1024;
/// Bound the decompressed binary manifest.
pub const MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;
/// Bound the sum of all declared uncompressed entry sizes.
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Reject Android app bundles that require extraction or a multi-APK install.
///
/// MAI currently accepts one standalone APK. Split APKs are also rejected
/// from their manifest metadata by [`inspect_apk`].
pub fn validate_standalone_apk_path(path: &Path) -> io::Result<()> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("apks") => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Android APK set bundles (.apks) are not supported; provide a single standalone APK",
        )),
        Some("xapk") => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "XAPK split bundles (.xapk) are not supported; provide a single standalone APK",
        )),
        Some("apkm") => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "APKM split bundles (.apkm) are not supported; provide a single standalone APK",
        )),
        Some("aab") => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Android App Bundles (.aab) are build/publishing archives, not installable standalone APKs",
        )),
        _ => Ok(()),
    }
}

/// ZIP stores entry counts as `u16`; this is the format maximum.
const MAX_ZIP_ENTRIES: usize = 65_535;
/// Sanity bound for binary-XML string pools.
const MAX_STRING_POOL_ITEMS: usize = 100_000;

/// End-of-central-directory signature (bytes `50 4B 05 06`).
const EOCD_SIG: u32 = 0x0605_4B50;
/// Central directory file header signature (bytes `50 4B 01 02`).
const CEN_SIG: u32 = 0x0201_4B50;
/// Local file header signature (bytes `50 4B 03 04`).
const LOC_SIG: u32 = 0x0403_4B50;
/// Optional data-descriptor signature (bytes `50 4B 07 08`).
const DESCRIPTOR_SIG: u32 = 0x0807_4B50;

/// Native library ABI directories understood by the inspector.
pub const ABI_ARM64_V8A: &str = "arm64-v8a";
pub const ABI_ARABIE_V7A: &str = "armeabi-v7a";
pub const ABI_ARMEABI: &str = "armeabi";
pub const ABI_X86_64: &str = "x86_64";
pub const ABI_X86: &str = "x86";

/// Inspection result for one APK file.
///
/// `valid_apk` is a structural verdict only: the ZIP container and the binary
/// manifest passed every check in [`inspect_apk`]. It says nothing about
/// signature validity or install trust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApkInfo {
    pub valid_apk: bool,
    pub supported_abis: Vec<String>,
    pub has_native_x86_64: bool,
    pub has_native_x86: bool,
    pub has_native_arm64: bool,
    pub has_native_arm32: bool,
    pub needs_arm_translation: bool,
    pub translation_method: String,
    pub files_count: usize,
    /// Required `manifest/@package`; validated with Android package rules.
    pub package_name: String,
    /// `manifest/@android:versionName`; `None` when absent or an unresolved
    /// resource reference.
    pub version_name: Option<String>,
    /// Combined `versionCodeMajor << 32 | versionCode`; `None` when neither
    /// attribute is present.
    pub version_code: Option<u64>,
    /// Numeric `uses-sdk/@android:minSdkVersion`; `None` when absent, an
    /// unresolved reference, or a non-numeric preview codename.
    pub min_sdk_version: Option<u32>,
    /// Numeric `uses-sdk/@android:targetSdkVersion`; same absence rules as
    /// [`Self::min_sdk_version`].
    pub target_sdk_version: Option<u32>,
    /// `application/@android:label` when it is a literal string.
    pub application_label: Option<String>,
    /// Literal `android:name` values from `uses-permission*` elements, in
    /// document order, de-duplicated.
    pub requested_permissions: Vec<String>,
    /// First activity or activity alias with both `MAIN` and `LAUNCHER` in
    /// the same intent filter. `None` means the manifest exposes no launcher
    /// component; callers must not invent one.
    pub launcher_activity: Option<String>,
    /// `manifest/@split` when present. A non-empty split APK is rejected by
    /// [`inspect_apk`] because it cannot be installed on its own.
    pub split_name: Option<String>,
    /// Signature verification status for the APK, from
    /// [`crate::signature::verify_apk_signature`]. `Unsigned` means no
    /// v2/v3 signing block was present; `Verified` means every check in the
    /// signature verifier passed.
    pub signature: crate::signature::ApkSignatureStatus,
}

/// Build a fail-closed invalid-data error.
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn read_u8(buf: &[u8], offset: usize) -> io::Result<u8> {
    buf.get(offset).copied().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!(
                "u8 read at offset {offset} exceeds buffer length {}",
                buf.len()
            ),
        )
    })
}

fn read_u16_le(buf: &[u8], offset: usize) -> io::Result<u16> {
    let end = offset
        .checked_add(2)
        .ok_or_else(|| invalid("u16 offset overflow"))?;
    let bytes = buf.get(offset..end).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!(
                "u16 read at offset {offset} exceeds buffer length {}",
                buf.len()
            ),
        )
    })?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32_le(buf: &[u8], offset: usize) -> io::Result<u32> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| invalid("u32 offset overflow"))?;
    let bytes = buf.get(offset..end).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!(
                "u32 read at offset {offset} exceeds buffer length {}",
                buf.len()
            ),
        )
    })?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

const CRC32_TABLE: [u32; 256] = make_crc32_table();

const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc = (crc >> 8) ^ CRC32_TABLE[((crc ^ byte as u32) & 0xFF) as usize];
    }
    !crc
}

fn known_abi(abi: &str) -> Option<&'static str> {
    [
        ABI_ARM64_V8A,
        ABI_ARABIE_V7A,
        ABI_ARMEABI,
        ABI_X86_64,
        ABI_X86,
    ]
    .into_iter()
    .find(|known| *known == abi)
}

/// Return the native ABI targeted by a file entry inside the APK.
///
/// A bare `lib/` or `lib/<abi>/` directory entry is legal and yields `None`.
/// A non-directory entry below an unknown ABI directory, or directly below
/// `lib/` without an ABI component, is rejected rather than silently ignored.
fn abi_of_entry(name: &str) -> io::Result<Option<&'static str>> {
    let Some(rest) = name.strip_prefix("lib/") else {
        return Ok(None);
    };
    if rest.is_empty() {
        return Ok(None);
    }
    match rest.split_once('/') {
        Some((abi, file)) => {
            let Some(abi) = known_abi(abi) else {
                return Err(invalid(format!("unsupported native ABI directory: {abi}")));
            };
            if file.is_empty() {
                Ok(None)
            } else {
                Ok(Some(abi))
            }
        }
        None => Err(invalid("native library entry has no ABI directory")),
    }
}

struct Eocd {
    cd_offset: usize,
    cd_size: usize,
    entries: usize,
    position: usize,
}

/// Locate the end-of-central-directory record.
fn find_eocd(data: &[u8]) -> io::Result<Eocd> {
    if data.len() < 22 {
        return Err(invalid("ZIP end-of-central-directory record not found"));
    }

    let max_scan = 22 + 0xFFFF;
    let start = data.len().saturating_sub(max_scan);
    let mut pos = data.len() - 22;
    loop {
        if read_u32_le(data, pos)? == EOCD_SIG {
            let comment_len = read_u16_le(data, pos + 20)? as usize;
            if pos + 22 + comment_len == data.len() {
                let disk = read_u16_le(data, pos + 4)?;
                let cd_disk = read_u16_le(data, pos + 6)?;
                let disk_entries = read_u16_le(data, pos + 8)?;
                let entries = read_u16_le(data, pos + 10)?;
                let cd_size = read_u32_le(data, pos + 12)?;
                let cd_offset = read_u32_le(data, pos + 16)?;

                if disk != 0 || cd_disk != 0 || disk_entries != entries {
                    return Err(invalid("multi-disk ZIP/APK is unsupported"));
                }
                if entries == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
                    return Err(invalid("ZIP64 APK is unsupported"));
                }

                return Ok(Eocd {
                    cd_offset: cd_offset as usize,
                    cd_size: cd_size as usize,
                    entries: entries as usize,
                    position: pos,
                });
            }
        }
        if pos == start {
            break;
        }
        pos -= 1;
    }
    Err(invalid("ZIP end-of-central-directory record not found"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ZipEntry {
    name: String,
    flags: u16,
    method: u16,
    crc32: u32,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

fn has_zip64_extra(mut extra: &[u8]) -> bool {
    while extra.len() >= 4 {
        let id = u16::from_le_bytes([extra[0], extra[1]]);
        let len = u16::from_le_bytes([extra[2], extra[3]]) as usize;
        if id == 0x0001 {
            return true;
        }
        let Some(end) = 4usize.checked_add(len) else {
            return true;
        };
        if end > extra.len() {
            return true;
        }
        extra = &extra[end..];
    }
    false
}

/// Parse and validate the ZIP central directory, returning its entries.
fn parse_central_directory(data: &[u8], eocd: &Eocd) -> io::Result<Vec<ZipEntry>> {
    if eocd.entries > MAX_ZIP_ENTRIES {
        return Err(invalid("APK contains too many ZIP entries"));
    }
    let cd_end = eocd
        .cd_offset
        .checked_add(eocd.cd_size)
        .ok_or_else(|| invalid("central directory bounds are inconsistent"))?;
    if cd_end != eocd.position {
        return Err(invalid("central directory bounds are inconsistent"));
    }

    let mut entries = Vec::with_capacity(eocd.entries.min(1024));
    let mut names = HashSet::new();
    let mut offset = eocd.cd_offset;
    let mut total_uncompressed = 0u64;

    for _ in 0..eocd.entries {
        if offset.checked_add(46).is_none_or(|end| end > cd_end) {
            return Err(invalid("truncated or malformed central directory"));
        }
        if read_u32_le(data, offset)? != CEN_SIG {
            return Err(invalid("truncated or malformed central directory"));
        }

        let flags = read_u16_le(data, offset + 8)?;
        let method = read_u16_le(data, offset + 10)?;
        let crc = read_u32_le(data, offset + 16)?;
        let compressed = read_u32_le(data, offset + 20)?;
        let uncompressed = read_u32_le(data, offset + 24)?;
        let name_len = read_u16_le(data, offset + 28)? as usize;
        let extra_len = read_u16_le(data, offset + 30)? as usize;
        let comment_len = read_u16_le(data, offset + 32)? as usize;
        let disk_start = read_u16_le(data, offset + 34)?;
        let local_offset = read_u32_le(data, offset + 42)?;

        if flags & 0x0001 != 0 || flags & 0x0040 != 0 {
            return Err(invalid("encrypted APK entry is unsupported"));
        }
        if method != 0 && method != 8 {
            return Err(invalid(format!(
                "unsupported ZIP compression method: {method}"
            )));
        }
        if disk_start != 0 {
            return Err(invalid("multi-disk ZIP entry is unsupported"));
        }
        if compressed == u32::MAX || uncompressed == u32::MAX || local_offset == u32::MAX {
            return Err(invalid("ZIP64 APK is unsupported"));
        }

        let name_start = offset + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| invalid("central directory entry exceeds bounds"))?;
        let extra_end = name_end
            .checked_add(extra_len)
            .ok_or_else(|| invalid("central directory entry exceeds bounds"))?;
        let next = extra_end
            .checked_add(comment_len)
            .ok_or_else(|| invalid("central directory entry exceeds bounds"))?;
        if next > cd_end {
            return Err(invalid("central directory entry exceeds bounds"));
        }

        let extra = data
            .get(name_end..extra_end)
            .ok_or_else(|| invalid("central directory entry exceeds bounds"))?;
        if has_zip64_extra(extra) {
            return Err(invalid("ZIP64 APK is unsupported"));
        }

        if name_len == 0 {
            return Err(invalid("ZIP entry name is empty"));
        }
        let name_bytes = data
            .get(name_start..name_end)
            .ok_or_else(|| invalid("central directory entry exceeds bounds"))?;
        if name_bytes.contains(&0) || name_bytes.contains(&b'\\') {
            return Err(invalid("ZIP entry name is invalid"));
        }
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| invalid("ZIP entry name is not valid UTF-8"))?
            .to_string();

        let lower_name = name.to_ascii_lowercase();
        if lower_name.ends_with(".apk")
            || lower_name.ends_with(".apks")
            || lower_name.ends_with(".xapk")
        {
            return Err(invalid("split APK/APKS/XAPK bundle input is unsupported"));
        }
        if !names.insert(name.clone()) {
            return Err(invalid("duplicate ZIP entry name"));
        }

        let compressed_size = compressed as usize;
        let uncompressed_size = uncompressed as usize;
        if method == 0 && compressed_size != uncompressed_size {
            return Err(invalid("ZIP entry size or CRC mismatch"));
        }
        total_uncompressed = total_uncompressed
            .checked_add(uncompressed as u64)
            .ok_or_else(|| invalid("APK uncompressed contents exceed 2 GiB limit"))?;
        if total_uncompressed > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(invalid("APK uncompressed contents exceed 2 GiB limit"));
        }

        entries.push(ZipEntry {
            name,
            flags,
            method,
            crc32: crc,
            compressed_size,
            uncompressed_size,
            local_header_offset: local_offset as usize,
        });
        offset = next;
    }

    if offset != cd_end {
        return Err(invalid("central directory entry count/size mismatch"));
    }
    Ok(entries)
}

/// Validate one local file header and return the occupied byte range
/// `(start, end)` in the archive, including an optional data descriptor.
fn verify_local_entry(
    data: &[u8],
    entry: &ZipEntry,
    cd_offset: usize,
) -> io::Result<(usize, usize)> {
    let local = entry.local_header_offset;
    if local.checked_add(30).is_none_or(|end| end > cd_offset) {
        return Err(invalid("ZIP local file header exceeds file bounds"));
    }
    if read_u32_le(data, local)? != LOC_SIG {
        return Err(invalid("ZIP local file header signature mismatch"));
    }

    let local_flags = read_u16_le(data, local + 6)?;
    let local_method = read_u16_le(data, local + 8)?;
    let local_crc = read_u32_le(data, local + 14)?;
    let local_compressed = read_u32_le(data, local + 18)?;
    let local_uncompressed = read_u32_le(data, local + 22)?;
    let name_len = read_u16_le(data, local + 26)? as usize;
    let extra_len = read_u16_le(data, local + 28)? as usize;

    let name_start = local + 30;
    let name_end = name_start
        .checked_add(name_len)
        .ok_or_else(|| invalid("ZIP local file header exceeds file bounds"))?;
    let data_start = name_end
        .checked_add(extra_len)
        .ok_or_else(|| invalid("ZIP local file header exceeds file bounds"))?;
    if data_start > cd_offset {
        return Err(invalid("ZIP local file header exceeds file bounds"));
    }

    let local_name = data
        .get(name_start..name_end)
        .ok_or_else(|| invalid("ZIP local file header exceeds file bounds"))?;
    if local_name != entry.name.as_bytes() {
        return Err(invalid("ZIP local and central names disagree"));
    }

    const RELEVANT_FLAGS: u16 = 0x0001 | 0x0008 | 0x0040;
    if local_method != entry.method || (local_flags ^ entry.flags) & RELEVANT_FLAGS != 0 {
        return Err(invalid("ZIP local and central headers disagree"));
    }
    if local_flags & 0x0001 != 0 || local_flags & 0x0040 != 0 {
        return Err(invalid("encrypted APK entry is unsupported"));
    }

    let data_end = data_start
        .checked_add(entry.compressed_size)
        .ok_or_else(|| invalid("ZIP entry data exceeds file bounds"))?;
    if data_end > cd_offset {
        return Err(invalid("ZIP entry data overlaps central directory"));
    }

    let has_descriptor = entry.flags & 0x0008 != 0;
    if has_descriptor {
        if local_crc != 0 && local_crc != entry.crc32 {
            return Err(invalid(
                "ZIP local sizes/CRC disagree with central directory",
            ));
        }
        if (local_compressed != 0 && local_compressed as usize != entry.compressed_size)
            || (local_uncompressed != 0 && local_uncompressed as usize != entry.uncompressed_size)
        {
            return Err(invalid(
                "ZIP local sizes/CRC disagree with central directory",
            ));
        }
        let descriptor_end = parse_data_descriptor(data, data_end, cd_offset, entry)?;
        Ok((local, descriptor_end))
    } else {
        if local_crc != entry.crc32
            || local_compressed as usize != entry.compressed_size
            || local_uncompressed as usize != entry.uncompressed_size
        {
            return Err(invalid(
                "ZIP local sizes/CRC disagree with central directory",
            ));
        }
        Ok((local, data_end))
    }
}

fn parse_data_descriptor(
    data: &[u8],
    offset: usize,
    cd_offset: usize,
    entry: &ZipEntry,
) -> io::Result<usize> {
    fn matches(data: &[u8], offset: usize, entry: &ZipEntry) -> io::Result<bool> {
        let crc = read_u32_le(data, offset)?;
        let compressed = read_u32_le(data, offset + 4)? as usize;
        let uncompressed = read_u32_le(data, offset + 8)? as usize;
        Ok(crc == entry.crc32
            && compressed == entry.compressed_size
            && uncompressed == entry.uncompressed_size)
    }

    if offset.checked_add(12).is_none_or(|end| end > cd_offset) {
        return Err(invalid("ZIP data descriptor exceeds file bounds"));
    }
    if read_u32_le(data, offset)? == DESCRIPTOR_SIG {
        if offset.checked_add(16).is_some_and(|end| end <= cd_offset)
            && matches(data, offset + 4, entry)?
        {
            return Ok(offset + 16);
        }
        if matches(data, offset, entry)? {
            return Ok(offset + 12);
        }
        return Err(invalid("ZIP data descriptor is invalid"));
    }
    if matches(data, offset, entry)? {
        Ok(offset + 12)
    } else {
        Err(invalid("ZIP data descriptor is invalid"))
    }
}

/// Validate every local entry, reject overlaps, and confirm compressed data
/// stays outside the central directory.
fn verify_local_entries(data: &[u8], entries: &[ZipEntry], cd_offset: usize) -> io::Result<()> {
    let mut ranges = Vec::with_capacity(entries.len());
    for entry in entries {
        ranges.push(verify_local_entry(data, entry, cd_offset)?);
    }
    ranges.sort_unstable();
    for pair in ranges.windows(2) {
        if pair[0].1 > pair[1].0 {
            return Err(invalid("ZIP local entries overlap"));
        }
    }
    Ok(())
}

fn manifest_entry(entries: &[ZipEntry]) -> io::Result<&ZipEntry> {
    let mut found = None;
    for entry in entries {
        if entry.name == "AndroidManifest.xml" {
            if found.is_some() {
                return Err(invalid("duplicate AndroidManifest.xml entry"));
            }
            found = Some(entry);
        }
    }
    found.ok_or_else(|| invalid("APK is missing AndroidManifest.xml"))
}

fn entry_payload<'a>(data: &'a [u8], entry: &ZipEntry) -> io::Result<&'a [u8]> {
    let local = entry.local_header_offset;
    let name_len = read_u16_le(data, local + 26)? as usize;
    let extra_len = read_u16_le(data, local + 28)? as usize;
    let start = local
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| invalid("ZIP entry data exceeds file bounds"))?;
    let end = start
        .checked_add(entry.compressed_size)
        .ok_or_else(|| invalid("ZIP entry data exceeds file bounds"))?;
    data.get(start..end)
        .ok_or_else(|| invalid("ZIP entry data exceeds file bounds"))
}

/// Read the manifest, inflating it only when it is deflate-compressed and
/// never producing more than [`MAX_MANIFEST_BYTES`] bytes.
fn read_manifest(data: &[u8], entry: &ZipEntry) -> io::Result<Vec<u8>> {
    if entry.uncompressed_size > MAX_MANIFEST_BYTES {
        return Err(invalid("manifest exceeds 16 MiB limit"));
    }
    let payload = entry_payload(data, entry)?;

    let manifest = if entry.method == 0 {
        if payload.len() > MAX_MANIFEST_BYTES {
            return Err(invalid("manifest exceeds 16 MiB limit"));
        }
        payload.to_vec()
    } else {
        let mut decoder = flate2::read::DeflateDecoder::new(payload);
        let mut output = Vec::with_capacity(entry.uncompressed_size.min(64 * 1024));
        let mut limited = decoder.by_ref().take(MAX_MANIFEST_BYTES as u64 + 1);
        limited
            .read_to_end(&mut output)
            .map_err(|error| invalid(format!("DEFLATE decompression failed: {error}")))?;
        if output.len() > MAX_MANIFEST_BYTES {
            return Err(invalid("manifest exceeds 16 MiB limit"));
        }
        output
    };

    if manifest.len() > entry.uncompressed_size {
        return Err(invalid("ZIP expanded size exceeds declared size"));
    }
    if manifest.len() != entry.uncompressed_size {
        return Err(invalid("DEFLATE decompressed size mismatch"));
    }
    if crc32(&manifest) != entry.crc32 {
        return Err(invalid("ZIP entry size or CRC mismatch"));
    }
    Ok(manifest)
}

/// Inspect an APK byte buffer and report its native ABI coverage and the
/// literal metadata from its binary manifest.
///
/// Structural checks performed before returning `Ok`:
///
/// * the input is within [`MAX_APK_BYTES`];
/// * one well-formed EOCD record, single-disk, non-ZIP64;
/// * a complete central directory with UTF-8, unique entry names and no
///   nested `.apk`/`.apks` split archives;
/// * every local header agrees with its central-directory record, every
///   payload range is bounds-checked and non-overlapping, and declared sizes
///   respect the 2 GiB uncompressed bound;
/// * exactly one `AndroidManifest.xml`, whose stored/inflated payload
///   matches its declared size and CRC-32 and parses as bounded binary XML.
///
/// A `manifest/@split` value is rejected with `split APK input is
/// unsupported`. Signature verification is intentionally out of scope.
pub fn inspect_apk(data: &[u8]) -> io::Result<ApkInfo> {
    if data.len() > MAX_APK_BYTES {
        return Err(invalid("APK exceeds 512 MiB input limit"));
    }

    let eocd = find_eocd(data)?;
    let entries = parse_central_directory(data, &eocd)?;
    verify_local_entries(data, &entries, eocd.cd_offset)?;

    let manifest = manifest_entry(&entries)?;
    let manifest_bytes = read_manifest(data, manifest)?;
    let info = parse_manifest(&manifest_bytes)?;
    if info.split_name.is_some() {
        return Err(invalid("split APK input is unsupported"));
    }

    let mut supported: Vec<String> = Vec::new();
    for entry in &entries {
        if let Some(abi) = abi_of_entry(&entry.name)?
            && !supported.iter().any(|value| value == abi)
        {
            supported.push(abi.to_string());
        }
    }
    supported.sort_unstable();

    let has_native_x86_64 = supported.iter().any(|abi| abi == ABI_X86_64);
    let has_native_x86 = supported.iter().any(|abi| abi == ABI_X86);
    let has_native_arm64 = supported.iter().any(|abi| abi == ABI_ARM64_V8A);
    let has_native_arm32 = supported
        .iter()
        .any(|abi| abi == ABI_ARABIE_V7A || abi == ABI_ARMEABI);
    // Android's 64-bit `ro.product.cpu.abilist` prefers `arm64-v8a` over 32-bit `x86`,
    // so an APK containing `arm64-v8a` + `x86` (without `x86_64`) still relies on ARM64
    // Native Bridge translation and must not bypass preflight checks.
    let needs_arm_translation =
        !has_native_x86_64 && (has_native_arm64 || (has_native_arm32 && !has_native_x86));

    // Signature verification is a separate trust boundary: the structural
    // result still succeeds, but the status records the cryptographic verdict.
    let signature = crate::signature::verify_apk_signature(data, eocd.cd_offset, eocd.position);

    Ok(ApkInfo {
        valid_apk: true,
        supported_abis: supported,
        has_native_x86_64,
        has_native_x86,
        has_native_arm64,
        has_native_arm32,
        needs_arm_translation,
        translation_method: if needs_arm_translation {
            "arm-native-bridge".to_string()
        } else {
            "none".to_string()
        },
        files_count: entries.len(),
        package_name: info.package_name,
        version_name: info.version_name,
        version_code: info.version_code,
        min_sdk_version: info.min_sdk_version,
        target_sdk_version: info.target_sdk_version,
        application_label: info.application_label,
        requested_permissions: info.requested_permissions,
        launcher_activity: info.launcher_activity,
        split_name: info.split_name,
        signature,
    })
}

const XML_CHUNK: u16 = 0x0003;
const STRING_POOL_CHUNK: u16 = 0x0001;
const RESOURCE_MAP_CHUNK: u16 = 0x0180;
const START_NAMESPACE_CHUNK: u16 = 0x0100;
const END_NAMESPACE_CHUNK: u16 = 0x0101;
const START_ELEMENT_CHUNK: u16 = 0x0102;
const END_ELEMENT_CHUNK: u16 = 0x0103;
const CDATA_CHUNK: u16 = 0x0104;

const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";
const MAX_XML_DEPTH: usize = 256;

const ATTR_LABEL: u32 = 0x0101_0001;
const ATTR_NAME: u32 = 0x0101_0003;
const ATTR_MIN_SDK: u32 = 0x0101_020C;
const ATTR_VERSION_CODE: u32 = 0x0101_021B;
const ATTR_VERSION_NAME: u32 = 0x0101_021C;
const ATTR_TARGET_SDK: u32 = 0x0101_0270;
const ATTR_VERSION_CODE_MAJOR: u32 = 0x0101_0576;

fn read_len8(chunk: &[u8], pos: &mut usize) -> io::Result<usize> {
    let first = read_u8(chunk, *pos)? as usize;
    *pos += 1;
    if first & 0x80 != 0 {
        let second = read_u8(chunk, *pos)? as usize;
        *pos += 1;
        Ok(((first & 0x7F) << 8) | second)
    } else {
        Ok(first)
    }
}

fn read_len16(chunk: &[u8], pos: &mut usize) -> io::Result<usize> {
    let first = read_u16_le(chunk, *pos)? as usize;
    *pos += 2;
    if first & 0x8000 != 0 {
        let second = read_u16_le(chunk, *pos)? as usize;
        *pos += 2;
        Ok(((first & 0x7FFF) << 16) | second)
    } else {
        Ok(first)
    }
}

/// Parse a `ResStringPool` chunk. `strings_start` is relative to the start of
/// this chunk, as required by the platform format.
fn parse_string_pool(chunk: &[u8]) -> io::Result<Vec<String>> {
    if chunk.len() < 28 {
        return Err(invalid("string pool header is truncated"));
    }
    let header_size = read_u16_le(chunk, 2)? as usize;
    let size = read_u32_le(chunk, 4)? as usize;
    let string_count = read_u32_le(chunk, 8)? as usize;
    let style_count = read_u32_le(chunk, 12)? as usize;
    let flags = read_u32_le(chunk, 16)?;
    let strings_start = read_u32_le(chunk, 20)? as usize;
    let styles_start = read_u32_le(chunk, 24)? as usize;

    if header_size < 28 || header_size > size || size != chunk.len() {
        return Err(invalid("string pool header is truncated"));
    }
    if string_count > MAX_STRING_POOL_ITEMS {
        return Err(invalid("string pool exceeds item limit"));
    }

    let offsets_end = header_size
        .checked_add(
            string_count
                .checked_mul(4)
                .ok_or_else(|| invalid("string pool offsets exceed chunk bounds"))?,
        )
        .and_then(|value| value.checked_add(style_count.checked_mul(4)?))
        .ok_or_else(|| invalid("string pool offsets exceed chunk bounds"))?;
    if offsets_end > size {
        return Err(invalid("string pool offsets exceed chunk bounds"));
    }
    if string_count > 0 && strings_start < offsets_end {
        return Err(invalid("string pool offsets exceed chunk bounds"));
    }
    if strings_start > size {
        return Err(invalid("string pool offsets exceed chunk bounds"));
    }
    if style_count > 0 {
        let styles_end = styles_start
            .checked_add(
                style_count
                    .checked_mul(4)
                    .ok_or_else(|| invalid("string pool offsets exceed chunk bounds"))?,
            )
            .ok_or_else(|| invalid("string pool offsets exceed chunk bounds"))?;
        if styles_start > size || styles_end > size {
            return Err(invalid("string pool offsets exceed chunk bounds"));
        }
    }

    let utf8 = flags & 0x100 != 0;
    let mut strings = Vec::with_capacity(string_count.min(1024));
    for index in 0..string_count {
        let relative = read_u32_le(chunk, header_size + index * 4)? as usize;
        let mut pos = strings_start
            .checked_add(relative)
            .ok_or_else(|| invalid("string offset exceeds pool"))?;
        if pos >= size {
            return Err(invalid("string offset exceeds pool"));
        }

        let value = if utf8 {
            // A UTF-8 string pool entry stores the UTF-16 length first and the
            // UTF-8 byte length second. The byte length is authoritative for
            // locating the payload; the UTF-16 length must be consumed or it is
            // mistaken for string data.
            let _utf16_len = read_len8(chunk, &mut pos)?;
            let len = read_len8(chunk, &mut pos)?;
            let end = pos
                .checked_add(len)
                .ok_or_else(|| invalid("string offset exceeds pool"))?;
            if end >= size {
                return Err(invalid("unterminated UTF-8 string"));
            }
            let bytes = chunk
                .get(pos..end)
                .ok_or_else(|| invalid("string offset exceeds pool"))?;
            let text = std::str::from_utf8(bytes)
                .map_err(|_| invalid("invalid UTF-8 string"))?
                .to_string();
            if chunk[end] != 0 {
                return Err(invalid("unterminated UTF-8 string"));
            }
            text
        } else {
            let len = read_len16(chunk, &mut pos)?;
            let byte_len = len
                .checked_mul(2)
                .ok_or_else(|| invalid("string offset exceeds pool"))?;
            let end = pos
                .checked_add(byte_len)
                .ok_or_else(|| invalid("string offset exceeds pool"))?;
            let terminator = end
                .checked_add(2)
                .ok_or_else(|| invalid("string offset exceeds pool"))?;
            if terminator > size {
                return Err(invalid("unterminated UTF-16 string"));
            }
            let mut units = Vec::with_capacity(len.min(1024));
            for offset in (pos..end).step_by(2) {
                units.push(read_u16_le(chunk, offset)?);
            }
            if read_u16_le(chunk, end)? != 0 {
                return Err(invalid("unterminated UTF-16 string"));
            }
            String::from_utf16(&units).map_err(|_| invalid("invalid UTF-16 string"))?
        };
        strings.push(value);
    }
    Ok(strings)
}

fn pool_string(strings: &[String], index: u32) -> io::Result<&str> {
    strings
        .get(index as usize)
        .map(String::as_str)
        .ok_or_else(|| invalid("string index exceeds pool"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttrKind {
    Package,
    Split,
    VersionCode,
    VersionCodeMajor,
    VersionName,
    MinSdk,
    TargetSdk,
    Label,
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AttrValue<'a> {
    Str(&'a str),
    Int(u32),
    Reference,
    Null,
    Unsupported(u8),
}

#[derive(Debug)]
struct Attribute<'a> {
    kind: AttrKind,
    value: AttrValue<'a>,
}

#[derive(Debug)]
struct StartElement<'a> {
    name: &'a str,
    attributes: Vec<Attribute<'a>>,
}

fn kind_from_id(id: u32) -> Option<AttrKind> {
    match id {
        ATTR_LABEL => Some(AttrKind::Label),
        ATTR_NAME => Some(AttrKind::Name),
        ATTR_MIN_SDK => Some(AttrKind::MinSdk),
        ATTR_VERSION_CODE => Some(AttrKind::VersionCode),
        ATTR_VERSION_NAME => Some(AttrKind::VersionName),
        ATTR_TARGET_SDK => Some(AttrKind::TargetSdk),
        ATTR_VERSION_CODE_MAJOR => Some(AttrKind::VersionCodeMajor),
        _ => None,
    }
}

fn kind_from_name(name: &str) -> Option<AttrKind> {
    match name {
        "versionCode" => Some(AttrKind::VersionCode),
        "versionCodeMajor" => Some(AttrKind::VersionCodeMajor),
        "versionName" => Some(AttrKind::VersionName),
        "minSdkVersion" => Some(AttrKind::MinSdk),
        "targetSdkVersion" => Some(AttrKind::TargetSdk),
        "label" => Some(AttrKind::Label),
        "name" => Some(AttrKind::Name),
        _ => None,
    }
}

fn classify(ns: Option<&str>, name: &str, resource_id: Option<u32>) -> Option<AttrKind> {
    if ns == Some(ANDROID_NS) {
        // The resource map is authoritative on Android; the name fallback
        // supports manifests that keep readable attribute names.
        resource_id
            .and_then(kind_from_id)
            .or_else(|| kind_from_name(name))
    } else if ns.is_none() {
        match name {
            "package" => Some(AttrKind::Package),
            "split" => Some(AttrKind::Split),
            _ => None,
        }
    } else {
        None
    }
}

fn parse_start_element<'a>(
    chunk: &'a [u8],
    strings: &'a [String],
    resource_map: &[u32],
) -> io::Result<StartElement<'a>> {
    if chunk.len() < 36 {
        return Err(invalid("start-element header is truncated"));
    }
    let header_size = read_u16_le(chunk, 2)? as usize;
    if header_size < 16 || header_size > chunk.len() {
        return Err(invalid("start-element header is truncated"));
    }
    let name_index = read_u32_le(chunk, 20)?;
    let name = pool_string(strings, name_index)?;

    let attr_start = read_u16_le(chunk, 24)? as usize;
    let attr_size = read_u16_le(chunk, 26)? as usize;
    let attr_count = read_u16_le(chunk, 28)? as usize;
    if attr_size < 20 || attr_start < 20 {
        return Err(invalid("invalid attribute table size"));
    }
    let table_start = 16usize
        .checked_add(attr_start)
        .ok_or_else(|| invalid("attribute table exceeds element bounds"))?;
    let table_end = table_start
        .checked_add(
            attr_count
                .checked_mul(attr_size)
                .ok_or_else(|| invalid("attribute table exceeds element bounds"))?,
        )
        .ok_or_else(|| invalid("attribute table exceeds element bounds"))?;
    if table_end > chunk.len() {
        return Err(invalid("attribute table exceeds element bounds"));
    }

    let mut attributes: Vec<Attribute<'a>> = Vec::with_capacity(attr_count.min(64));
    for index in 0..attr_count {
        let offset = table_start + index * attr_size;
        let ns_index = read_u32_le(chunk, offset)?;
        let attr_name_index = read_u32_le(chunk, offset + 4)?;
        let raw_index = read_u32_le(chunk, offset + 8)?;
        let value_size = read_u16_le(chunk, offset + 12)? as usize;
        let data_type = read_u8(chunk, offset + 15)?;
        let data = read_u32_le(chunk, offset + 16)?;

        if value_size < 8 {
            return Err(invalid("typed attribute value is malformed"));
        }
        if attr_name_index == u32::MAX {
            return Err(invalid("attribute name index is invalid"));
        }
        let attr_name = pool_string(strings, attr_name_index)?;
        let ns = if ns_index == u32::MAX {
            None
        } else {
            Some(pool_string(strings, ns_index)?)
        };
        if raw_index != u32::MAX {
            let _ = pool_string(strings, raw_index)?;
        }

        let value = match data_type {
            0x00 => AttrValue::Null,
            0x01 | 0x02 | 0x07 | 0x08 => AttrValue::Reference,
            0x03 => AttrValue::Str(pool_string(strings, data)?),
            0x10 | 0x11 => AttrValue::Int(data),
            other => AttrValue::Unsupported(other),
        };

        let resource_id = resource_map
            .get(attr_name_index as usize)
            .copied()
            .filter(|id| *id != 0);
        let Some(kind) = classify(ns, attr_name, resource_id) else {
            continue;
        };
        if attributes.iter().any(|attribute| attribute.kind == kind) {
            return Err(invalid("duplicate manifest attribute"));
        }
        attributes.push(Attribute { kind, value });
    }

    Ok(StartElement { name, attributes })
}

fn parse_end_element<'a>(chunk: &[u8], strings: &'a [String]) -> io::Result<&'a str> {
    if chunk.len() < 24 {
        return Err(invalid("end-element chunk is truncated"));
    }
    let header_size = read_u16_le(chunk, 2)? as usize;
    if header_size < 16 || header_size > chunk.len() {
        return Err(invalid("end-element chunk is truncated"));
    }
    let name_index = read_u32_le(chunk, 20)?;
    pool_string(strings, name_index)
}

fn attr_string<'a>(attributes: &[Attribute<'a>], kind: AttrKind) -> io::Result<Option<&'a str>> {
    let Some(attribute) = attributes.iter().find(|value| value.kind == kind) else {
        return Ok(None);
    };
    match attribute.value {
        AttrValue::Str(value) => Ok(Some(value)),
        AttrValue::Reference | AttrValue::Null => Ok(None),
        AttrValue::Int(_) | AttrValue::Unsupported(_) => {
            Err(invalid("typed attribute value is malformed"))
        }
    }
}

fn attr_integer(
    attributes: &[Attribute<'_>],
    kind: AttrKind,
    allow_codename: bool,
) -> io::Result<Option<u32>> {
    let Some(attribute) = attributes.iter().find(|value| value.kind == kind) else {
        return Ok(None);
    };
    match attribute.value {
        AttrValue::Int(value) => {
            if value > i32::MAX as u32 {
                Err(invalid("attribute value is negative"))
            } else {
                Ok(Some(value))
            }
        }
        AttrValue::Str(_) if allow_codename => Ok(None),
        AttrValue::Reference | AttrValue::Null => Ok(None),
        AttrValue::Str(_) | AttrValue::Unsupported(_) => {
            Err(invalid("typed attribute value is malformed"))
        }
    }
}

fn has_attr(attributes: &[Attribute<'_>], kind: AttrKind) -> bool {
    attributes.iter().any(|attribute| attribute.kind == kind)
}

fn combine_version_code(code: Option<u32>, major: Option<u32>) -> io::Result<Option<u64>> {
    match (code, major) {
        (None, None) => Ok(None),
        (Some(code), None) => Ok(Some(code as u64)),
        (None, Some(_)) => Err(invalid("versionCodeMajor requires versionCode")),
        (Some(code), Some(major)) => Ok(Some(((major as u64) << 32) | code as u64)),
    }
}

fn valid_package_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 255 {
        return false;
    }
    let mut at_segment_start = true;
    let mut has_separator = false;
    for byte in name.bytes() {
        match byte {
            b'.' => {
                if at_segment_start {
                    return false;
                }
                at_segment_start = true;
                has_separator = true;
            }
            b'a'..=b'z' | b'A'..=b'Z' => at_segment_start = false,
            b'0'..=b'9' | b'_' => {
                if at_segment_start {
                    return false;
                }
            }
            _ => return false,
        }
    }
    !at_segment_start && has_separator
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ManifestInfo {
    package_name: String,
    version_name: Option<String>,
    version_code: Option<u64>,
    min_sdk_version: Option<u32>,
    target_sdk_version: Option<u32>,
    application_label: Option<String>,
    requested_permissions: Vec<String>,
    launcher_activity: Option<String>,
    split_name: Option<String>,
}

/// Parse an uncompressed binary `AndroidManifest.xml` and return only its
/// required package name.
///
/// This is the public entry point used by callers that already hold a manifest
/// byte stream. [`inspect_apk`] performs the full archive validation first.
pub fn parse_manifest_package(data: &[u8]) -> io::Result<String> {
    Ok(parse_manifest(data)?.package_name)
}

fn parse_resource_map(chunk: &[u8], header_size: usize) -> io::Result<Vec<u32>> {
    if header_size < 8 || header_size > chunk.len() {
        return Err(invalid("binary XML chunk exceeds bounds"));
    }
    let bytes = &chunk[header_size..];
    if bytes.len() % 4 != 0 {
        return Err(invalid("binary XML chunk exceeds bounds"));
    }
    let mut map = Vec::with_capacity(bytes.len() / 4);
    for offset in (header_size..chunk.len()).step_by(4) {
        map.push(read_u32_le(chunk, offset)?);
    }
    Ok(map)
}

fn parse_manifest(xml: &[u8]) -> io::Result<ManifestInfo> {
    if xml.len() < 8 {
        return Err(invalid("malformed binary XML document header"));
    }
    if read_u16_le(xml, 0)? != XML_CHUNK {
        return Err(invalid("malformed binary XML document header"));
    }
    let header_size = read_u16_le(xml, 2)? as usize;
    let size = read_u32_le(xml, 4)? as usize;
    if header_size < 8 || header_size > size {
        return Err(invalid("malformed binary XML document header"));
    }
    if size > xml.len() {
        return Err(invalid("binary XML chunk exceeds bounds"));
    }
    if size != xml.len() {
        return Err(invalid("binary manifest size is invalid"));
    }

    let mut strings: Option<Vec<String>> = None;
    let mut resource_map: Vec<u32> = Vec::new();
    let mut saw_resource_map = false;
    let mut stack: Vec<String> = Vec::new();
    let mut saw_manifest = false;
    let mut saw_uses_sdk = false;
    let mut saw_application = false;

    let mut package_name: Option<String> = None;
    let mut version_name: Option<String> = None;
    let mut version_code: Option<u64> = None;
    let mut min_sdk_version: Option<u32> = None;
    let mut target_sdk_version: Option<u32> = None;
    let mut application_label: Option<String> = None;
    let mut requested_permissions: Vec<String> = Vec::new();
    let mut current_activity: Option<String> = None;
    let mut current_activity_is_launcher = false;
    let mut filter_has_main = false;
    let mut filter_has_launcher = false;
    let mut launcher_activity: Option<String> = None;
    let mut split_name: Option<String> = None;

    let mut pos = header_size;
    while pos < size {
        if pos.checked_add(8).is_none_or(|end| end > size) {
            return Err(invalid("truncated binary XML chunk header"));
        }
        let chunk_type = read_u16_le(xml, pos)?;
        let chunk_header = read_u16_le(xml, pos + 2)? as usize;
        let chunk_size = read_u32_le(xml, pos + 4)? as usize;
        if chunk_header < 8 || chunk_size < chunk_header {
            return Err(invalid("binary XML chunk exceeds bounds"));
        }
        let end = pos
            .checked_add(chunk_size)
            .ok_or_else(|| invalid("binary XML chunk exceeds bounds"))?;
        if end > size {
            return Err(invalid("binary XML chunk exceeds bounds"));
        }
        let chunk = &xml[pos..end];

        match chunk_type {
            STRING_POOL_CHUNK => {
                if strings.is_some() || !stack.is_empty() {
                    return Err(invalid("duplicate or misplaced string pool"));
                }
                strings = Some(parse_string_pool(chunk)?);
            }
            RESOURCE_MAP_CHUNK => {
                if strings.is_none() {
                    return Err(invalid("resource map precedes string pool"));
                }
                if saw_resource_map || !stack.is_empty() {
                    return Err(invalid("duplicate or misplaced resource map"));
                }
                resource_map = parse_resource_map(chunk, chunk_header)?;
                saw_resource_map = true;
            }
            START_NAMESPACE_CHUNK | END_NAMESPACE_CHUNK => {
                if chunk_header < 16 || chunk_size < 24 {
                    return Err(invalid("truncated binary XML chunk header"));
                }
                let pool = strings
                    .as_ref()
                    .ok_or_else(|| invalid("binary XML element precedes string pool"))?;
                let prefix = read_u32_le(chunk, 16)?;
                let uri = read_u32_le(chunk, 20)?;
                if prefix != u32::MAX {
                    let _ = pool_string(pool, prefix)?;
                }
                let _ = pool_string(pool, uri)?;
            }
            START_ELEMENT_CHUNK => {
                let pool = strings
                    .as_ref()
                    .ok_or_else(|| invalid("binary XML element precedes string pool"))?;
                let element = parse_start_element(chunk, pool, &resource_map)?;
                let depth = stack.len();

                if depth == 0 {
                    if saw_manifest {
                        return Err(invalid("duplicate manifest root element"));
                    }
                    if element.name != "manifest" {
                        return Err(invalid("binary XML root element must be manifest"));
                    }
                    saw_manifest = true;

                    let package = attr_string(&element.attributes, AttrKind::Package)?
                        .ok_or_else(|| invalid("manifest package name is invalid"))?;
                    if !valid_package_name(package) {
                        return Err(invalid("manifest package name is invalid"));
                    }
                    package_name = Some(package.to_string());
                    version_name = attr_string(&element.attributes, AttrKind::VersionName)?
                        .map(str::to_string);
                    version_code = combine_version_code(
                        attr_integer(&element.attributes, AttrKind::VersionCode, false)?,
                        attr_integer(&element.attributes, AttrKind::VersionCodeMajor, false)?,
                    )?;
                    if has_attr(&element.attributes, AttrKind::Split) {
                        let split = attr_string(&element.attributes, AttrKind::Split)?.ok_or_else(
                            || invalid("manifest split attribute is not a literal string"),
                        )?;
                        split_name = Some(split.to_string());
                    }
                } else if depth == 1 && stack[0] == "manifest" {
                    match element.name {
                        "uses-sdk" => {
                            if saw_uses_sdk {
                                return Err(invalid("duplicate uses-sdk element"));
                            }
                            saw_uses_sdk = true;
                            min_sdk_version =
                                attr_integer(&element.attributes, AttrKind::MinSdk, true)?;
                            target_sdk_version =
                                attr_integer(&element.attributes, AttrKind::TargetSdk, true)?;
                        }
                        "uses-permission" | "uses-permission-sdk-23" | "uses-permission-sdk-m" => {
                            let name = attr_string(&element.attributes, AttrKind::Name)?
                                .ok_or_else(|| {
                                    invalid("uses-permission name is not a literal string")
                                })?;
                            if name.is_empty() {
                                return Err(invalid("uses-permission name is empty"));
                            }
                            if !requested_permissions
                                .iter()
                                .any(|permission| permission == name)
                            {
                                requested_permissions.push(name.to_string());
                            }
                        }
                        "application" => {
                            if saw_application {
                                return Err(invalid("duplicate application element"));
                            }
                            saw_application = true;
                            application_label = attr_string(&element.attributes, AttrKind::Label)?
                                .map(str::to_string);
                        }
                        _ => {}
                    }
                }

                if depth == 2
                    && stack.first().is_some_and(|name| name == "manifest")
                    && stack.get(1).is_some_and(|name| name == "application")
                    && matches!(element.name, "activity" | "activity-alias")
                {
                    current_activity =
                        attr_string(&element.attributes, AttrKind::Name)?.map(str::to_string);
                    current_activity_is_launcher = false;
                } else if depth == 3
                    && stack
                        .get(2)
                        .is_some_and(|name| matches!(name.as_str(), "activity" | "activity-alias"))
                    && element.name == "intent-filter"
                {
                    filter_has_main = false;
                    filter_has_launcher = false;
                } else if depth == 4 && stack.get(3).is_some_and(|name| name == "intent-filter") {
                    let component_name = attr_string(&element.attributes, AttrKind::Name)?;
                    match (element.name, component_name) {
                        ("action", Some("android.intent.action.MAIN")) => {
                            filter_has_main = true;
                        }
                        ("category", Some("android.intent.category.LAUNCHER")) => {
                            filter_has_launcher = true;
                        }
                        _ => {}
                    }
                }

                if depth >= MAX_XML_DEPTH {
                    return Err(invalid("binary XML nesting is too deep"));
                }
                stack.push(element.name.to_string());
            }
            END_ELEMENT_CHUNK => {
                let pool = strings
                    .as_ref()
                    .ok_or_else(|| invalid("binary XML element precedes string pool"))?;
                let name = parse_end_element(chunk, pool)?;
                let expected = stack
                    .pop()
                    .ok_or_else(|| invalid("binary XML elements are unbalanced"))?;
                if expected != name {
                    return Err(invalid("binary XML elements are unbalanced"));
                }
                if name == "intent-filter"
                    && stack.len() == 3
                    && stack.last().is_some_and(|parent| {
                        matches!(parent.as_str(), "activity" | "activity-alias")
                    })
                {
                    current_activity_is_launcher |= filter_has_main && filter_has_launcher;
                    filter_has_main = false;
                    filter_has_launcher = false;
                } else if matches!(name, "activity" | "activity-alias")
                    && stack.len() == 2
                    && current_activity_is_launcher
                    && launcher_activity.is_none()
                {
                    if let Some(activity) = current_activity.take() {
                        let qualified = if activity.starts_with('.') {
                            format!("{}{activity}", package_name.as_deref().unwrap_or_default())
                        } else if activity.contains('.') {
                            activity
                        } else {
                            format!(
                                "{}.{}",
                                package_name.as_deref().unwrap_or_default(),
                                activity
                            )
                        };
                        launcher_activity = Some(qualified);
                    }
                    current_activity_is_launcher = false;
                } else if matches!(name, "activity" | "activity-alias") && stack.len() == 2 {
                    current_activity = None;
                    current_activity_is_launcher = false;
                }
            }
            CDATA_CHUNK => {
                if chunk_header < 16 || chunk_size < 28 {
                    return Err(invalid("truncated binary XML chunk header"));
                }
                let pool = strings
                    .as_ref()
                    .ok_or_else(|| invalid("binary XML element precedes string pool"))?;
                let _ = pool_string(pool, read_u32_le(chunk, 16)?)?;
                if read_u8(chunk, 23)? == 0x03 {
                    let _ = pool_string(pool, read_u32_le(chunk, 24)?)?;
                }
            }
            other => {
                return Err(invalid(format!(
                    "unsupported binary XML chunk type 0x{other:04X}"
                )));
            }
        }

        pos = end;
    }

    if !stack.is_empty() {
        return Err(invalid("binary XML elements are unbalanced"));
    }
    let Some(package_name) = package_name else {
        return Err(invalid("binary XML has no complete manifest root element"));
    };

    Ok(ManifestInfo {
        package_name,
        version_name,
        version_code,
        min_sdk_version,
        target_sdk_version,
        application_label,
        requested_permissions,
        launcher_activity,
        split_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn app_bundle_paths_are_rejected_explicitly() {
        assert!(validate_standalone_apk_path(Path::new("sample.APK")).is_ok());
        for path in ["sample.apks", "sample.XAPK", "sample.apkm", "sample.aab"] {
            let error = validate_standalone_apk_path(Path::new(path)).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            assert!(error.to_string().contains("standalone APK"));
        }
    }

    fn push_u16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn intern<'a>(strings: &mut Vec<&'a str>, value: &'a str) -> u32 {
        if let Some(index) = strings.iter().position(|existing| *existing == value) {
            index as u32
        } else {
            strings.push(value);
            (strings.len() - 1) as u32
        }
    }

    #[derive(Clone, Copy)]
    enum Val {
        Str(&'static str),
        Int(i32),
        Ref(u32),
    }

    #[derive(Clone, Copy)]
    struct AttrSpec {
        ns: Option<&'static str>,
        name: &'static str,
        value: Val,
    }

    fn attr(ns: Option<&'static str>, name: &'static str, value: Val) -> AttrSpec {
        AttrSpec { ns, name, value }
    }

    enum Event {
        Start(&'static str, Vec<AttrSpec>),
        End(&'static str),
    }

    fn start(name: &'static str, attrs: Vec<AttrSpec>) -> Event {
        Event::Start(name, attrs)
    }

    fn end(name: &'static str) -> Event {
        Event::End(name)
    }

    fn resource_id(name: &str) -> u32 {
        match name {
            "label" => ATTR_LABEL,
            "name" => ATTR_NAME,
            "minSdkVersion" => ATTR_MIN_SDK,
            "versionCode" => ATTR_VERSION_CODE,
            "versionName" => ATTR_VERSION_NAME,
            "targetSdkVersion" => ATTR_TARGET_SDK,
            "versionCodeMajor" => ATTR_VERSION_CODE_MAJOR,
            _ => 0,
        }
    }

    fn encode_utf8_length(out: &mut Vec<u8>, length: usize) {
        if length < 0x80 {
            out.push(length as u8);
        } else {
            out.push(((length >> 8) as u8) | 0x80);
            out.push((length & 0xFF) as u8);
        }
    }

    fn encode_utf16_length(out: &mut Vec<u8>, length: usize) {
        if length < 0x8000 {
            push_u16(out, length as u16);
        } else {
            push_u16(out, ((length >> 16) as u16) | 0x8000);
            push_u16(out, (length & 0xFFFF) as u16);
        }
    }

    fn namespace_chunk(kind: u16, prefix: u32, uri: u32) -> Vec<u8> {
        let mut out = Vec::new();
        push_u16(&mut out, kind);
        push_u16(&mut out, 16);
        push_u32(&mut out, 24);
        push_u32(&mut out, 1);
        push_u32(&mut out, u32::MAX);
        push_u32(&mut out, prefix);
        push_u32(&mut out, uri);
        out
    }

    /// Encode a minimal but standards-shaped binary XML document. When
    /// `utf8` is false the string pool uses UTF-16, exercising the second
    /// decoder branch. A resource map is always emitted so attribute
    /// classification is tested through the platform path.
    fn axml(events: &[Event], utf8: bool) -> Vec<u8> {
        let mut strings: Vec<&'static str> = Vec::new();
        let mut has_android_ns = false;
        for event in events {
            match event {
                Event::Start(name, attrs) => {
                    intern(&mut strings, name);
                    for attribute in attrs {
                        if let Some(ns) = attribute.ns {
                            has_android_ns = true;
                            intern(&mut strings, ns);
                        }
                        intern(&mut strings, attribute.name);
                        if let Val::Str(value) = attribute.value {
                            intern(&mut strings, value);
                        }
                    }
                }
                Event::End(name) => {
                    intern(&mut strings, name);
                }
            }
        }
        if has_android_ns {
            intern(&mut strings, "android");
            intern(&mut strings, ANDROID_NS);
        }

        let count = strings.len();
        let mut offsets = Vec::with_capacity(count);
        let mut data = Vec::new();
        for value in &strings {
            offsets.push(data.len() as u32);
            if utf8 {
                // The platform format stores the UTF-16 length before the
                // UTF-8 byte length. They differ for non-ASCII strings.
                encode_utf8_length(&mut data, value.encode_utf16().count());
                encode_utf8_length(&mut data, value.len());
                data.extend_from_slice(value.as_bytes());
                data.push(0);
            } else {
                let units: Vec<u16> = value.encode_utf16().collect();
                encode_utf16_length(&mut data, units.len());
                for unit in units {
                    push_u16(&mut data, unit);
                }
                push_u16(&mut data, 0);
            }
        }

        let strings_start = 28 + 4 * count;
        let mut body = Vec::new();
        push_u16(&mut body, STRING_POOL_CHUNK);
        push_u16(&mut body, 28);
        push_u32(&mut body, (strings_start + data.len()) as u32);
        push_u32(&mut body, count as u32);
        push_u32(&mut body, 0);
        push_u32(&mut body, if utf8 { 0x100 } else { 0 });
        push_u32(&mut body, strings_start as u32);
        push_u32(&mut body, 0);
        for offset in offsets {
            push_u32(&mut body, offset);
        }
        body.extend_from_slice(&data);

        let map_size = 8 + 4 * count;
        push_u16(&mut body, RESOURCE_MAP_CHUNK);
        push_u16(&mut body, 8);
        push_u32(&mut body, map_size as u32);
        for value in &strings {
            push_u32(&mut body, resource_id(value));
        }

        if has_android_ns {
            let prefix = intern(&mut strings, "android");
            let uri = intern(&mut strings, ANDROID_NS);
            body.extend(namespace_chunk(START_NAMESPACE_CHUNK, prefix, uri));
        }

        for event in events {
            match event {
                Event::Start(name, attrs) => {
                    let chunk_size = 36 + 20 * attrs.len();
                    push_u16(&mut body, START_ELEMENT_CHUNK);
                    push_u16(&mut body, 16);
                    push_u32(&mut body, chunk_size as u32);
                    push_u32(&mut body, 1);
                    push_u32(&mut body, u32::MAX);
                    push_u32(&mut body, u32::MAX);
                    push_u32(
                        &mut body,
                        strings
                            .iter()
                            .position(|value| *value == *name)
                            .expect("element name interned") as u32,
                    );
                    push_u16(&mut body, 20);
                    push_u16(&mut body, 20);
                    push_u16(&mut body, attrs.len() as u16);
                    push_u16(&mut body, 0);
                    push_u16(&mut body, 0);
                    push_u16(&mut body, 0);
                    for attribute in attrs {
                        let ns = attribute
                            .ns
                            .map(|value| {
                                strings
                                    .iter()
                                    .position(|item| *item == value)
                                    .expect("namespace interned")
                                    as u32
                            })
                            .unwrap_or(u32::MAX);
                        push_u32(&mut body, ns);
                        push_u32(
                            &mut body,
                            strings
                                .iter()
                                .position(|value| *value == attribute.name)
                                .expect("attribute name interned")
                                as u32,
                        );
                        match attribute.value {
                            Val::Str(value) => {
                                let index = strings
                                    .iter()
                                    .position(|item| *item == value)
                                    .expect("string value interned")
                                    as u32;
                                push_u32(&mut body, index);
                                push_u16(&mut body, 8);
                                body.push(0);
                                body.push(0x03);
                                push_u32(&mut body, index);
                            }
                            Val::Int(value) => {
                                push_u32(&mut body, u32::MAX);
                                push_u16(&mut body, 8);
                                body.push(0);
                                body.push(0x10);
                                push_u32(&mut body, value as u32);
                            }
                            Val::Ref(value) => {
                                push_u32(&mut body, u32::MAX);
                                push_u16(&mut body, 8);
                                body.push(0);
                                body.push(0x01);
                                push_u32(&mut body, value);
                            }
                        }
                    }
                }
                Event::End(name) => {
                    push_u16(&mut body, END_ELEMENT_CHUNK);
                    push_u16(&mut body, 16);
                    push_u32(&mut body, 24);
                    push_u32(&mut body, 1);
                    push_u32(&mut body, u32::MAX);
                    push_u32(&mut body, u32::MAX);
                    push_u32(
                        &mut body,
                        strings
                            .iter()
                            .position(|value| *value == *name)
                            .expect("element name interned") as u32,
                    );
                }
            }
        }

        if has_android_ns {
            let prefix = intern(&mut strings, "android");
            let uri = intern(&mut strings, ANDROID_NS);
            body.extend(namespace_chunk(END_NAMESPACE_CHUNK, prefix, uri));
        }

        let mut out = Vec::new();
        push_u16(&mut out, XML_CHUNK);
        push_u16(&mut out, 8);
        push_u32(&mut out, (8 + body.len()) as u32);
        out.extend_from_slice(&body);
        out
    }

    struct ApkEntrySpec<'a> {
        name: &'a str,
        data: &'a [u8],
        method: u16,
    }

    fn entry<'a>(name: &'a str, data: &'a [u8]) -> ApkEntrySpec<'a> {
        ApkEntrySpec {
            name,
            data,
            method: 0,
        }
    }

    fn deflated_entry<'a>(name: &'a str, data: &'a [u8]) -> ApkEntrySpec<'a> {
        ApkEntrySpec {
            name,
            data,
            method: 8,
        }
    }

    fn build_apk(entries: &[ApkEntrySpec<'_>]) -> Vec<u8> {
        let mut local = Vec::new();
        let mut central = Vec::new();
        for spec in entries {
            let payload = if spec.method == 8 {
                let mut encoder =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(spec.data).expect("deflate input");
                encoder.finish().expect("deflate output")
            } else {
                spec.data.to_vec()
            };
            let crc = crc32(spec.data);
            let offset = local.len() as u32;

            push_u32(&mut local, LOC_SIG);
            push_u16(&mut local, 20);
            push_u16(&mut local, 0);
            push_u16(&mut local, spec.method);
            push_u16(&mut local, 0);
            push_u16(&mut local, 0);
            push_u32(&mut local, crc);
            push_u32(&mut local, payload.len() as u32);
            push_u32(&mut local, spec.data.len() as u32);
            push_u16(&mut local, spec.name.len() as u16);
            push_u16(&mut local, 0);
            local.extend_from_slice(spec.name.as_bytes());
            local.extend_from_slice(&payload);

            push_u32(&mut central, CEN_SIG);
            push_u16(&mut central, 20);
            push_u16(&mut central, 20);
            push_u16(&mut central, 0);
            push_u16(&mut central, spec.method);
            push_u16(&mut central, 0);
            push_u16(&mut central, 0);
            push_u32(&mut central, crc);
            push_u32(&mut central, payload.len() as u32);
            push_u32(&mut central, spec.data.len() as u32);
            push_u16(&mut central, spec.name.len() as u16);
            push_u16(&mut central, 0);
            push_u16(&mut central, 0);
            push_u16(&mut central, 0);
            push_u16(&mut central, 0);
            push_u32(&mut central, 0);
            push_u32(&mut central, offset);
            central.extend_from_slice(spec.name.as_bytes());
        }

        let cd_offset = local.len() as u32;
        let cd_size = central.len() as u32;
        local.extend_from_slice(&central);
        push_u32(&mut local, EOCD_SIG);
        push_u16(&mut local, 0);
        push_u16(&mut local, 0);
        push_u16(&mut local, entries.len() as u16);
        push_u16(&mut local, entries.len() as u16);
        push_u32(&mut local, cd_size);
        push_u32(&mut local, cd_offset);
        push_u16(&mut local, 0);
        local
    }

    fn eocd_offset(apk: &[u8]) -> usize {
        apk.len() - 22
    }

    fn central_offset(apk: &[u8]) -> usize {
        let offset = eocd_offset(apk);
        u32::from_le_bytes(apk[offset + 16..offset + 20].try_into().unwrap()) as usize
    }

    #[allow(clippy::too_many_arguments)]
    fn manifest_events(
        package: Option<&'static str>,
        version_name: Option<&'static str>,
        version_code: Option<i32>,
        min_sdk: Option<i32>,
        target_sdk: Option<i32>,
        permission: Option<&'static str>,
        label: Option<&'static str>,
        split: Option<&'static str>,
    ) -> Vec<Event> {
        let mut root = Vec::new();
        if let Some(package) = package {
            root.push(attr(None, "package", Val::Str(package)));
        }
        if let Some(version_name) = version_name {
            root.push(attr(
                Some(ANDROID_NS),
                "versionName",
                Val::Str(version_name),
            ));
        }
        if let Some(version_code) = version_code {
            root.push(attr(
                Some(ANDROID_NS),
                "versionCode",
                Val::Int(version_code),
            ));
        }
        if let Some(split) = split {
            root.push(attr(None, "split", Val::Str(split)));
        }

        let mut events = vec![start("manifest", root)];
        if min_sdk.is_some() || target_sdk.is_some() {
            let mut attrs = Vec::new();
            if let Some(min_sdk) = min_sdk {
                attrs.push(attr(Some(ANDROID_NS), "minSdkVersion", Val::Int(min_sdk)));
            }
            if let Some(target_sdk) = target_sdk {
                attrs.push(attr(
                    Some(ANDROID_NS),
                    "targetSdkVersion",
                    Val::Int(target_sdk),
                ));
            }
            events.push(start("uses-sdk", attrs));
            events.push(end("uses-sdk"));
        }
        if let Some(permission) = permission {
            events.push(start(
                "uses-permission",
                vec![attr(Some(ANDROID_NS), "name", Val::Str(permission))],
            ));
            events.push(end("uses-permission"));
        }
        if let Some(label) = label {
            events.push(start(
                "application",
                vec![attr(Some(ANDROID_NS), "label", Val::Str(label))],
            ));
            events.push(end("application"));
        }
        events.push(end("manifest"));
        events
    }

    fn set_u16(buffer: &mut [u8], offset: usize, value: u16) {
        buffer[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn set_u32(buffer: &mut [u8], offset: usize, value: u32) {
        buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn assert_error_contains(result: io::Result<ApkInfo>, needle: &str) {
        match result {
            Ok(info) => panic!("expected an error, got {info:?}"),
            Err(error) => assert!(
                error.to_string().contains(needle),
                "expected error containing {needle:?}, got {error}"
            ),
        }
    }

    #[test]
    fn test_inspect_apk_extracts_manifest_metadata() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                Some("1.2.3"),
                Some(42),
                Some(24),
                Some(34),
                Some("android.permission.INTERNET"),
                Some("Probe App"),
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/x86_64/libprobe.so", b"so"),
        ]);
        let info = inspect_apk(&apk).expect("valid synthetic APK");
        assert!(info.valid_apk);
        assert_eq!(info.package_name, "com.example.probe");
        assert_eq!(info.version_name.as_deref(), Some("1.2.3"));
        assert_eq!(info.version_code, Some(42));
        assert_eq!(info.min_sdk_version, Some(24));
        assert_eq!(info.target_sdk_version, Some(34));
        assert_eq!(info.application_label.as_deref(), Some("Probe App"));
        assert_eq!(
            info.requested_permissions,
            vec!["android.permission.INTERNET".to_string()]
        );
        assert_eq!(info.split_name, None);
        assert_eq!(info.supported_abis, vec![ABI_X86_64.to_string()]);
        assert!(info.has_native_x86_64);
        assert!(!info.needs_arm_translation);
        assert_eq!(info.files_count, 2);
    }

    #[test]
    fn test_inspect_apk_reports_unsigned_signature_status() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        let info = inspect_apk(&apk).expect("valid synthetic APK");
        assert!(matches!(
            info.signature,
            crate::signature::ApkSignatureStatus::Unsigned
        ));
    }

    #[test]
    fn test_inspect_apk_finds_manifest_package_from_raw_deflate() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.deflated"),
                None,
                Some(1),
                Some(21),
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            deflated_entry("AndroidManifest.xml", &manifest),
            entry("classes.dex", b"dex"),
        ]);
        let info = inspect_apk(&apk).expect("deflated manifest");
        assert_eq!(info.package_name, "com.example.deflated");
        assert_eq!(info.min_sdk_version, Some(21));
        assert_eq!(info.target_sdk_version, None);
        assert_eq!(info.files_count, 2);
    }

    #[test]
    fn test_parse_manifest_package() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                Some("1.0"),
                Some(3),
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        assert_eq!(
            parse_manifest_package(&manifest).expect("package"),
            "com.example.probe"
        );
    }

    #[test]
    fn test_parse_manifest_package_invalid() {
        let manifest = axml(
            &manifest_events(Some("com..bad"), None, None, None, None, None, None, None),
            true,
        );
        assert!(parse_manifest_package(&manifest).is_err());
    }

    #[test]
    fn test_missing_package_name_is_rejected() {
        let manifest = axml(
            &manifest_events(None, None, None, None, None, None, None, None),
            true,
        );
        assert!(parse_manifest_package(&manifest).is_err());
    }

    #[test]
    fn test_invalid_binary_axml_is_rejected() {
        assert!(parse_manifest_package(b"not a binary xml document").is_err());
        assert!(parse_manifest_package(&[]).is_err());
    }

    #[test]
    fn test_truncated_manifest_is_rejected() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        assert!(parse_manifest_package(&manifest[..manifest.len() - 1]).is_err());
    }

    #[test]
    fn test_unbalanced_binary_xml_is_rejected() {
        let mut manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        assert_eq!(
            &manifest[manifest.len() - 24..manifest.len() - 20],
            &[0x03, 0x01, 0x10, 0x00]
        );
        manifest.truncate(manifest.len() - 24);
        let new_size = manifest.len() as u32;
        set_u32(&mut manifest, 4, new_size);
        assert!(parse_manifest_package(&manifest).is_err());
    }

    #[test]
    fn test_negative_sdk_value_is_rejected() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                Some(-1),
                None,
                None,
                None,
                None,
            ),
            true,
        );
        assert!(parse_manifest_package(&manifest).is_err());
    }

    #[test]
    fn test_reference_version_name_is_absent_not_fabricated() {
        let events = vec![
            start(
                "manifest",
                vec![
                    attr(None, "package", Val::Str("com.example.probe")),
                    attr(Some(ANDROID_NS), "versionName", Val::Ref(0x7F01_0001)),
                ],
            ),
            end("manifest"),
        ];
        let info = parse_manifest(&axml(&events, true)).expect("manifest");
        assert_eq!(info.package_name, "com.example.probe");
        assert_eq!(info.version_name, None);
        assert_eq!(info.version_code, None);
    }

    #[test]
    fn test_reference_version_code_and_sdk_are_absent() {
        let events = vec![
            start(
                "manifest",
                vec![
                    attr(None, "package", Val::Str("com.example.probe")),
                    attr(Some(ANDROID_NS), "versionCode", Val::Ref(0x7F01_021B)),
                ],
            ),
            start(
                "uses-sdk",
                vec![attr(
                    Some(ANDROID_NS),
                    "minSdkVersion",
                    Val::Ref(0x7F01_020C),
                )],
            ),
            end("uses-sdk"),
            end("manifest"),
        ];
        let info = parse_manifest(&axml(&events, true)).expect("manifest");
        assert_eq!(info.version_code, None);
        assert_eq!(info.min_sdk_version, None);
    }

    #[test]
    fn test_utf16_string_pool_is_supported() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.utf16"),
                Some("2.0"),
                Some(9),
                None,
                None,
                None,
                Some("UTF16"),
                None,
            ),
            false,
        );
        let info = parse_manifest(&manifest).expect("UTF-16 manifest");
        assert_eq!(info.package_name, "com.example.utf16");
        assert_eq!(info.version_name.as_deref(), Some("2.0"));
        assert_eq!(info.application_label.as_deref(), Some("UTF16"));
    }

    /// A UTF-8 pool entry stores the UTF-16 length before the UTF-8 byte
    /// length. For non-ASCII text the two differ; the parser must consume the
    /// first length and slice exactly the byte count from the second.
    #[test]
    fn test_utf8_string_pool_uses_byte_length_for_non_ascii() {
        let events = manifest_events(
            Some("com.example.utf8"),
            Some("1.0"),
            Some(1),
            None,
            None,
            None,
            Some("日本語ラベル"),
            None,
        );
        let info = parse_manifest(&axml(&events, true)).expect("UTF-8 manifest");
        assert_eq!(info.package_name, "com.example.utf8");
        assert_eq!(info.application_label.as_deref(), Some("日本語ラベル"));
    }

    #[test]
    fn test_version_code_major_is_combined() {
        let events = vec![
            start(
                "manifest",
                vec![
                    attr(None, "package", Val::Str("com.example.probe")),
                    attr(Some(ANDROID_NS), "versionCode", Val::Int(7)),
                    attr(Some(ANDROID_NS), "versionCodeMajor", Val::Int(2)),
                ],
            ),
            end("manifest"),
        ];
        let info = parse_manifest(&axml(&events, true)).expect("manifest");
        assert_eq!(info.version_code, Some((2u64 << 32) | 7));
    }

    #[test]
    fn test_version_code_major_without_code_is_rejected() {
        let events = vec![
            start(
                "manifest",
                vec![
                    attr(None, "package", Val::Str("com.example.probe")),
                    attr(Some(ANDROID_NS), "versionCodeMajor", Val::Int(2)),
                ],
            ),
            end("manifest"),
        ];
        assert!(parse_manifest(&axml(&events, true)).is_err());
    }

    #[test]
    fn test_split_manifest_is_rejected_by_inspector() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                Some("config.arm64"),
            ),
            true,
        );
        let apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        assert_error_contains(inspect_apk(&apk), "split APK input is unsupported");
    }

    #[test]
    fn test_split_apk_archive_is_rejected() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("splits/config.arm64.apk", b"split"),
        ]);
        assert_error_contains(
            inspect_apk(&apk),
            "split APK/APKS/XAPK bundle input is unsupported",
        );

        let xapk_bundle = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("bundle.xapk", b"nested"),
        ]);
        assert_error_contains(
            inspect_apk(&xapk_bundle),
            "split APK/APKS/XAPK bundle input is unsupported",
        );
    }

    #[test]
    fn test_pure_java_apk_has_no_native_abi() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("classes.dex", b"dex"),
        ]);
        let info = inspect_apk(&apk).expect("pure Java APK");
        assert!(info.supported_abis.is_empty());
        assert!(!info.has_native_x86_64);
        assert!(!info.has_native_x86);
        assert!(!info.has_native_arm64);
        assert!(!info.has_native_arm32);
        assert!(!info.needs_arm_translation);
        assert_eq!(info.translation_method, "none");
    }

    #[test]
    fn test_arm64_only_apk_needs_translation() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/arm64-v8a/libtest.so", b"so"),
        ]);
        let info = inspect_apk(&apk).expect("arm64 APK");
        assert_eq!(info.supported_abis, vec![ABI_ARM64_V8A.to_string()]);
        assert!(info.has_native_arm64);
        assert!(!info.has_native_arm32);
        assert!(!info.has_native_x86_64);
        assert!(!info.has_native_x86);
        assert!(info.needs_arm_translation);
        assert_eq!(info.translation_method, "arm-native-bridge");
    }

    #[test]
    fn test_armeabi_and_armeabi_v7a_apks_inspect_cleanly() {
        let manifest = minimal_manifest();
        let legacy_apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/armeabi/liblegacy.so", b"so"),
        ]);
        let legacy = inspect_apk(&legacy_apk).expect("legacy armeabi APK");
        assert_eq!(legacy.supported_abis, vec![ABI_ARMEABI.to_string()]);
        assert!(legacy.has_native_arm32);
        assert!(!legacy.has_native_arm64);
        assert!(!legacy.has_native_x86);
        assert!(!legacy.has_native_x86_64);
        assert!(legacy.needs_arm_translation);
        assert_eq!(legacy.translation_method, "arm-native-bridge");

        let v7a_apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/armeabi-v7a/libv7a.so", b"so"),
        ]);
        let v7a = inspect_apk(&v7a_apk).expect("armeabi-v7a APK");
        assert_eq!(v7a.supported_abis, vec![ABI_ARABIE_V7A.to_string()]);
        assert!(v7a.has_native_arm32);
        assert!(!v7a.has_native_arm64);
        assert!(v7a.needs_arm_translation);

        let x86_apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/x86/libx86.so", b"so"),
        ]);
        let x86 = inspect_apk(&x86_apk).expect("x86 APK");
        assert!(x86.has_native_x86);
        assert!(!x86.has_native_x86_64);
        assert!(!x86.has_native_arm32);
        assert!(!x86.needs_arm_translation);
        assert_eq!(x86.translation_method, "none");
    }

    #[test]
    fn test_x86_64_and_arm64_apk_no_translation() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/x86_64/libtest.so", b"so"),
            entry("lib/arm64-v8a/libtest.so", b"so"),
        ]);
        let info = inspect_apk(&apk).expect("multi-ABI APK");
        assert_eq!(
            info.supported_abis,
            vec![ABI_ARM64_V8A.to_string(), ABI_X86_64.to_string()]
        );
        assert!(info.has_native_x86_64);
        assert!(info.has_native_arm64);
        assert!(!info.needs_arm_translation);
    }

    #[test]
    fn test_arm64_and_x86_without_x86_64_needs_arm_translation() {
        let manifest = minimal_manifest();
        let arm64_x86_apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/arm64-v8a/libtest.so", b"so"),
            entry("lib/x86/libtest.so", b"so"),
        ]);
        let info = inspect_apk(&arm64_x86_apk).expect("arm64+x86 APK");
        assert!(!info.has_native_x86_64);
        assert!(info.has_native_x86);
        assert!(info.has_native_arm64);
        assert!(!info.has_native_arm32);
        assert!(
            info.needs_arm_translation,
            "arm64-v8a + x86 without x86_64 must require ARM translation"
        );
        assert_eq!(info.translation_method, "arm-native-bridge");

        // arm32 + x86 (without arm64) can run natively on x86 without ARM translation.
        let arm32_x86_apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/armeabi-v7a/libtest.so", b"so"),
            entry("lib/x86/libtest.so", b"so"),
        ]);
        let arm32_x86 = inspect_apk(&arm32_x86_apk).expect("arm32+x86 APK");
        assert!(!arm32_x86.needs_arm_translation);
        assert_eq!(arm32_x86.translation_method, "none");
    }

    #[test]
    fn test_abi_of_entry_detection() {
        assert_eq!(
            abi_of_entry("lib/arm64-v8a/libfoo.so").unwrap(),
            Some(ABI_ARM64_V8A)
        );
        assert_eq!(
            abi_of_entry("lib/x86_64/libfoo.so").unwrap(),
            Some(ABI_X86_64)
        );
        assert_eq!(
            abi_of_entry("lib/armeabi-v7a/libfoo.so").unwrap(),
            Some(ABI_ARABIE_V7A)
        );
        assert_eq!(
            abi_of_entry("lib/armeabi/libfoo.so").unwrap(),
            Some(ABI_ARMEABI)
        );
        assert_eq!(abi_of_entry("lib/x86/libfoo.so").unwrap(), Some(ABI_X86));
        assert_eq!(abi_of_entry("lib/").unwrap(), None);
        assert_eq!(abi_of_entry("lib/x86_64/").unwrap(), None);
        assert_eq!(abi_of_entry("AndroidManifest.xml").unwrap(), None);
        assert_eq!(abi_of_entry("assets/www/index.html").unwrap(), None);
        assert!(abi_of_entry("lib/unknownabi/libfoo.so").is_err());
        assert!(abi_of_entry("lib/libfoo.so").is_err());
    }

    #[test]
    fn test_legal_lib_directory_entries_are_ignored() {
        let manifest = axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        );
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("lib/", b""),
            entry("lib/x86_64/", b""),
            entry("lib/x86_64/libfoo.so", b"so"),
        ]);
        let info = inspect_apk(&apk).expect("legal directory entries");
        assert_eq!(info.supported_abis, vec![ABI_X86_64.to_string()]);
    }

    fn minimal_manifest() -> Vec<u8> {
        axml(
            &manifest_events(
                Some("com.example.probe"),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            true,
        )
    }

    #[test]
    fn test_invalid_apk_is_rejected() {
        assert!(inspect_apk(&[]).is_err());
        assert!(inspect_apk(b"not a zip archive").is_err());
    }

    #[test]
    fn test_truncated_central_directory_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        let eocd = eocd_offset(&apk);
        let cd_size = u32::from_le_bytes(apk[eocd + 12..eocd + 16].try_into().unwrap());
        set_u32(&mut apk, eocd + 12, cd_size - 1);
        assert_error_contains(
            inspect_apk(&apk),
            "central directory bounds are inconsistent",
        );
    }

    #[test]
    fn test_nonzero_disk_start_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        let eocd = eocd_offset(&apk);
        set_u16(&mut apk, eocd + 4, 1);
        assert_error_contains(inspect_apk(&apk), "multi-disk ZIP/APK is unsupported");
    }

    #[test]
    fn test_cd_size_large_value() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        let length = apk.len() as u32;
        let eocd = eocd_offset(&apk);
        set_u32(&mut apk, eocd + 12, length);
        assert_error_contains(
            inspect_apk(&apk),
            "central directory bounds are inconsistent",
        );
    }

    #[test]
    fn test_zip64_apk_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        let eocd = eocd_offset(&apk);
        set_u16(&mut apk, eocd + 8, u16::MAX);
        set_u16(&mut apk, eocd + 10, u16::MAX);
        assert_error_contains(inspect_apk(&apk), "ZIP64 APK is unsupported");
    }

    #[test]
    fn test_encrypted_entry_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        let cd = central_offset(&apk);
        set_u16(&mut apk, cd + 8, 1);
        assert_error_contains(inspect_apk(&apk), "encrypted APK entry is unsupported");
    }

    #[test]
    fn test_duplicate_entry_names_are_rejected() {
        let manifest = minimal_manifest();
        let apk = build_apk(&[
            entry("AndroidManifest.xml", &manifest),
            entry("classes.dex", b"one"),
            entry("classes.dex", b"two"),
        ]);
        assert_error_contains(inspect_apk(&apk), "duplicate ZIP entry name");
    }

    #[test]
    fn test_central_directory_crc_mismatch_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        // Stored manifest payload begins after the 30-byte local header and
        // the 19-byte entry name.
        apk[49] ^= 0xFF;
        assert_error_contains(inspect_apk(&apk), "ZIP entry size or CRC mismatch");
    }

    #[test]
    fn test_local_and_central_names_disagree_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        apk[30] = b'X';
        assert_error_contains(inspect_apk(&apk), "ZIP local and central names disagree");
    }

    #[test]
    fn test_local_sizes_disagree_with_central_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        set_u32(&mut apk, 18, 1);
        assert_error_contains(
            inspect_apk(&apk),
            "ZIP local sizes/CRC disagree with central directory",
        );
    }

    #[test]
    fn test_local_header_signature_mismatch_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[entry("AndroidManifest.xml", &manifest)]);
        set_u32(&mut apk, 0, 0x1111_1111);
        assert_error_contains(
            inspect_apk(&apk),
            "ZIP local file header signature mismatch",
        );
    }

    #[test]
    fn test_overlapping_local_entries_are_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[
            entry("a.bin", b"abcd"),
            entry("AndroidManifest.xml", &manifest),
        ]);
        // Extend the first stored entry so its payload reaches into the second
        // local header, while keeping local and central declarations equal.
        set_u32(&mut apk, 18, 45);
        set_u32(&mut apk, 22, 45);
        let cd = central_offset(&apk);
        set_u32(&mut apk, cd + 20, 45);
        set_u32(&mut apk, cd + 24, 45);
        assert_error_contains(inspect_apk(&apk), "ZIP local entries overlap");
    }

    #[test]
    fn test_zip_entry_data_overlaps_central_directory_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[
            entry("a.bin", b"abcd"),
            entry("AndroidManifest.xml", &manifest),
        ]);
        let cd = central_offset(&apk) as u32;
        set_u32(&mut apk, 18, cd);
        set_u32(&mut apk, 22, cd);
        set_u32(&mut apk, cd as usize + 20, cd);
        set_u32(&mut apk, cd as usize + 24, cd);
        assert_error_contains(
            inspect_apk(&apk),
            "ZIP entry data overlaps central directory",
        );
    }

    #[test]
    fn test_missing_manifest_is_rejected() {
        let apk = build_apk(&[entry("classes.dex", b"dex")]);
        assert_error_contains(inspect_apk(&apk), "APK is missing AndroidManifest.xml");
    }

    #[test]
    fn test_malformed_string_pool_offset_is_rejected() {
        let mut manifest = minimal_manifest();
        // The first string-pool chunk starts at offset 8; its offset array
        // starts after the 28-byte pool header.
        set_u32(&mut manifest, 8 + 28, 0x00FF_FFFF);
        assert!(parse_manifest_package(&manifest).is_err());
    }

    #[test]
    fn test_unknown_binary_xml_chunk_is_rejected() {
        let mut manifest = minimal_manifest();
        set_u16(&mut manifest, 8, 0x7777);
        assert!(parse_manifest_package(&manifest).is_err());
    }

    #[test]
    fn test_non_manifest_root_is_rejected() {
        let events = vec![
            start(
                "application",
                vec![attr(Some(ANDROID_NS), "label", Val::Str("App"))],
            ),
            end("application"),
        ];
        assert!(parse_manifest(&axml(&events, true)).is_err());
    }

    #[test]
    fn test_duplicate_manifest_root_is_rejected() {
        let events = vec![
            start(
                "manifest",
                vec![attr(None, "package", Val::Str("com.example.probe"))],
            ),
            end("manifest"),
            start(
                "manifest",
                vec![attr(None, "package", Val::Str("com.example.probe"))],
            ),
            end("manifest"),
        ];
        assert!(parse_manifest(&axml(&events, true)).is_err());
    }

    #[test]
    fn test_permission_reference_is_rejected() {
        let events = vec![
            start(
                "manifest",
                vec![attr(None, "package", Val::Str("com.example.probe"))],
            ),
            start(
                "uses-permission",
                vec![attr(Some(ANDROID_NS), "name", Val::Ref(0x7F01_0002))],
            ),
            end("uses-permission"),
            end("manifest"),
        ];
        assert!(parse_manifest(&axml(&events, true)).is_err());
    }

    #[test]
    fn test_application_label_reference_is_absent() {
        let events = vec![
            start(
                "manifest",
                vec![attr(None, "package", Val::Str("com.example.probe"))],
            ),
            start(
                "application",
                vec![attr(Some(ANDROID_NS), "label", Val::Ref(0x7F01_0003))],
            ),
            end("application"),
            end("manifest"),
        ];
        let info = parse_manifest(&axml(&events, true)).expect("manifest");
        assert_eq!(info.application_label, None);
    }

    #[test]
    fn test_launcher_activity_requires_main_and_launcher_in_same_filter() {
        let events = vec![
            start(
                "manifest",
                vec![attr(None, "package", Val::Str("com.example.app"))],
            ),
            start("application", vec![]),
            start(
                "activity",
                vec![attr(Some(ANDROID_NS), "name", Val::Str(".MainActivity"))],
            ),
            start("intent-filter", vec![]),
            start(
                "action",
                vec![attr(
                    Some(ANDROID_NS),
                    "name",
                    Val::Str("android.intent.action.MAIN"),
                )],
            ),
            end("action"),
            start(
                "category",
                vec![attr(
                    Some(ANDROID_NS),
                    "name",
                    Val::Str("android.intent.category.LAUNCHER"),
                )],
            ),
            end("category"),
            end("intent-filter"),
            end("activity"),
            end("application"),
            end("manifest"),
        ];
        let info = parse_manifest(&axml(&events, true)).expect("manifest");
        assert_eq!(
            info.launcher_activity.as_deref(),
            Some("com.example.app.MainActivity")
        );
    }

    #[test]
    fn test_manifest_without_launcher_activity_stays_unknown() {
        let events = vec![
            start(
                "manifest",
                vec![attr(None, "package", Val::Str("com.example.app"))],
            ),
            start("application", vec![]),
            start(
                "activity",
                vec![attr(
                    Some(ANDROID_NS),
                    "name",
                    Val::Str(".InternalActivity"),
                )],
            ),
            end("activity"),
            end("application"),
            end("manifest"),
        ];
        let info = parse_manifest(&axml(&events, true)).expect("manifest");
        assert_eq!(info.launcher_activity, None);
    }

    #[test]
    fn test_manifest_exceeding_limit_is_rejected() {
        let entry = ZipEntry {
            name: "AndroidManifest.xml".to_string(),
            flags: 0,
            method: 8,
            crc32: 0,
            compressed_size: 0,
            uncompressed_size: MAX_MANIFEST_BYTES + 1,
            local_header_offset: 0,
        };
        let data = [0u8; 64];
        assert!(read_manifest(&data, &entry).is_err());
    }

    #[test]
    fn test_declared_expansion_is_rejected() {
        let manifest = minimal_manifest();
        let mut apk = build_apk(&[deflated_entry("AndroidManifest.xml", &manifest)]);
        // Local header is at offset 0; the first central header starts at the
        // declared central-directory offset.
        set_u32(&mut apk, 22, 1);
        let cd = central_offset(&apk);
        set_u32(&mut apk, cd + 24, 1);
        assert_error_contains(inspect_apk(&apk), "ZIP expanded size exceeds declared size");
    }
}
