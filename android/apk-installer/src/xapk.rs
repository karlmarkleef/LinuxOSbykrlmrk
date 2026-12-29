//! Safe, pure-Rust XAPK / Split-APK / OBB manifest validation and planning.
//!
//! Pipeline supported by this module:
//! `XAPK -> Validate -> Extract -> Inspect Manifest -> Resolve APK Set ->`
//! `Install APK Set -> Place OBB -> Verify Installation`.
//!
//! Security guarantees:
//! - Rejects ZIP-slip / path traversal (`..`, absolute paths, backslashes).
//! - Rejects embedded arbitrary scripts (`.sh`, `.py`, `.exe`, `.bat`, `.ps1`, `.js`).
//! - Rejects nested bundle archives (`.xapk`, `.apks`, `.aab`, `.apkm`).
//! - Binds every OBB destination strictly to `Android/obb/<package_name>/<file>.obb`.
//! - Never executes code embedded in the archive.

use std::fmt;
use std::path::Path;

/// Maximum number of entries allowed inside a single XAPK archive.
pub const MAX_XAPK_ENTRIES: usize = 512;

/// Maximum allowed size of `manifest.json` inside an XAPK archive (256 KiB).
pub const MAX_XAPK_MANIFEST_BYTES: usize = 256 * 1024;

/// Disallowed executable/script extensions inside XAPK archives.
const FORBIDDEN_EXTENSIONS: &[&str] = &[
    ".sh", ".bash", ".py", ".pl", ".rb", ".exe", ".bat", ".cmd", ".ps1", ".js", ".xapk", ".apks",
    ".aab", ".apkm",
];

/// Errors produced during XAPK validation and install planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XapkError {
    /// Archive path failed traversal or type validation.
    UnsafePath(String),
    /// `manifest.json` is missing, malformed, or exceeds size limits.
    InvalidManifest(String),
    /// Package name or version metadata is invalid or mismatched across splits.
    PackageMismatch(String),
    /// OBB destination path escapes `Android/obb/<package_name>/`.
    UnsafeObbPath(String),
    /// Archive contains no installable APK entries.
    MissingApk,
}

impl fmt::Display for XapkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafePath(msg) => write!(f, "unsafe XAPK archive path: {msg}"),
            Self::InvalidManifest(msg) => write!(f, "invalid XAPK manifest: {msg}"),
            Self::PackageMismatch(msg) => write!(f, "XAPK package mismatch: {msg}"),
            Self::UnsafeObbPath(msg) => write!(f, "unsafe OBB install path: {msg}"),
            Self::MissingApk => write!(f, "XAPK archive contains no installable APK files"),
        }
    }
}

impl std::error::Error for XapkError {}

/// One APK entry declared in an XAPK `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XapkSplitEntry {
    /// Relative path of the APK inside the XAPK archive.
    pub file: String,
    /// Split identifier (e.g. `base`, `config.arm64_v8a`, `config.en`).
    pub id: String,
}

/// One OBB expansion entry declared in an XAPK `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XapkObbEntry {
    /// Relative path of the OBB file inside the XAPK archive.
    pub file: String,
    /// Relative destination inside Android shared storage (`Android/obb/<pkg>/...`).
    pub install_path: String,
}

/// Parsed subset of XAPK `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XapkManifest {
    pub package_name: String,
    pub version_code: String,
    pub version_name: String,
    pub split_apks: Vec<XapkSplitEntry>,
    pub expansions: Vec<XapkObbEntry>,
}

/// Validate a relative entry path inside an XAPK archive.
pub fn validate_safe_archive_path(raw: &str) -> Result<(), XapkError> {
    if raw.is_empty() || raw.contains('\0') || raw.starts_with('/') || raw.contains('\\') {
        return Err(XapkError::UnsafePath(raw.to_string()));
    }
    if raw
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(XapkError::UnsafePath(raw.to_string()));
    }
    let lower = raw.to_ascii_lowercase();
    for ext in FORBIDDEN_EXTENSIONS {
        if lower.ends_with(ext) {
            return Err(XapkError::UnsafePath(format!(
                "forbidden entry type: {raw}"
            )));
        }
    }
    Ok(())
}

/// Validate an Android package name (dotted identifier segments).
pub fn is_valid_package_name(pkg: &str) -> bool {
    let mut segments = 0usize;
    for seg in pkg.split('.') {
        segments += 1;
        if seg.is_empty() {
            return false;
        }
        let mut chars = seg.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !first.is_ascii_alphabetic() {
            return false;
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return false;
        }
    }
    segments >= 2
}

/// Validate that an OBB destination path stays strictly inside `Android/obb/<pkg>/`.
pub fn validate_safe_obb_install_path(package_name: &str, raw: &str) -> Result<(), XapkError> {
    if !is_valid_package_name(package_name) {
        return Err(XapkError::PackageMismatch(format!(
            "invalid package name: {package_name}"
        )));
    }
    validate_safe_archive_path(raw).map_err(|_| XapkError::UnsafeObbPath(raw.to_string()))?;
    let expected_prefix = format!("Android/obb/{package_name}/");
    if !raw.starts_with(&expected_prefix) {
        return Err(XapkError::UnsafeObbPath(format!(
            "expected prefix {expected_prefix}, got {raw}"
        )));
    }
    let file_name = &raw[expected_prefix.len()..];
    if file_name.contains('/') || !file_name.to_ascii_lowercase().ends_with(".obb") {
        return Err(XapkError::UnsafeObbPath(format!(
            "OBB target must be a direct .obb file under {expected_prefix}: {raw}"
        )));
    }
    Ok(())
}

/// Extract a top-level string field from simple JSON text without extra dependencies.
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)?;
    let rest = json[start + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// Validate raw XAPK `manifest.json` bytes and verify package/entry invariants.
pub fn parse_and_validate_manifest_stub(
    bytes: &[u8],
    split_apks: Vec<XapkSplitEntry>,
    expansions: Vec<XapkObbEntry>,
) -> Result<XapkManifest, XapkError> {
    if bytes.is_empty() || bytes.len() > MAX_XAPK_MANIFEST_BYTES {
        return Err(XapkError::InvalidManifest(format!(
            "manifest size {} out of bounds",
            bytes.len()
        )));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| XapkError::InvalidManifest("manifest.json is not valid UTF-8".to_string()))?;
    let package_name = extract_json_string(text, "package_name")
        .ok_or_else(|| XapkError::InvalidManifest("missing package_name".to_string()))?;
    if !is_valid_package_name(&package_name) {
        return Err(XapkError::InvalidManifest(format!(
            "invalid package_name: {package_name}"
        )));
    }
    let version_code = extract_json_string(text, "version_code").unwrap_or_else(|| "0".to_string());
    let version_name = extract_json_string(text, "version_name").unwrap_or_default();

    if split_apks.is_empty() {
        return Err(XapkError::MissingApk);
    }
    for split in &split_apks {
        validate_safe_archive_path(&split.file)?;
        if !split.file.to_ascii_lowercase().ends_with(".apk") {
            return Err(XapkError::UnsafePath(format!(
                "split entry is not an .apk: {}",
                split.file
            )));
        }
    }
    for obb in &expansions {
        validate_safe_archive_path(&obb.file)?;
        if !obb.file.to_ascii_lowercase().ends_with(".obb") {
            return Err(XapkError::UnsafeObbPath(format!(
                "expansion entry is not an .obb: {}",
                obb.file
            )));
        }
        validate_safe_obb_install_path(&package_name, &obb.install_path)?;
    }

    Ok(XapkManifest {
        package_name,
        version_code,
        version_name,
        split_apks,
        expansions,
    })
}

/// Remove a staging directory cleanly if an XAPK install fails mid-way.
pub fn cleanup_staging_dir(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        std::fs::remove_dir_all(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_single_and_split_xapk_manifest() {
        let json =
            br#"{"package_name":"org.example.app","version_code":"42","version_name":"1.2.3"}"#;
        let splits = vec![
            XapkSplitEntry {
                file: "org.example.app.apk".to_string(),
                id: "base".to_string(),
            },
            XapkSplitEntry {
                file: "config.arm64_v8a.apk".to_string(),
                id: "config.arm64_v8a".to_string(),
            },
        ];
        let obbs = vec![XapkObbEntry {
            file: "Android/obb/org.example.app/main.42.org.example.app.obb".to_string(),
            install_path: "Android/obb/org.example.app/main.42.org.example.app.obb".to_string(),
        }];
        let manifest = parse_and_validate_manifest_stub(json, splits, obbs).expect("valid");
        assert_eq!(manifest.package_name, "org.example.app");
        assert_eq!(manifest.version_code, "42");
        assert_eq!(manifest.split_apks.len(), 2);
        assert_eq!(manifest.expansions.len(), 1);
    }

    #[test]
    fn rejects_zip_slip_and_embedded_scripts() {
        assert!(validate_safe_archive_path("../evil.apk").is_err());
        assert!(validate_safe_archive_path("/abs/base.apk").is_err());
        assert!(validate_safe_archive_path("dir\\base.apk").is_err());
        assert!(validate_safe_archive_path("install.sh").is_err());
        assert!(validate_safe_archive_path("nested.xapk").is_err());
    }

    #[test]
    fn rejects_obb_outside_package_directory() {
        assert!(
            validate_safe_obb_install_path(
                "org.example.app",
                "Android/obb/com.other.app/main.1.obb"
            )
            .is_err()
        );
        assert!(
            validate_safe_obb_install_path(
                "org.example.app",
                "Android/obb/org.example.app/../evil.obb"
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_missing_manifest_package_or_apk() {
        assert!(parse_and_validate_manifest_stub(b"{}", vec![], vec![]).is_err());
        let json = br#"{"package_name":"org.example.app"}"#;
        assert!(parse_and_validate_manifest_stub(json, vec![], vec![]).is_err());
    }
}
