//! APK inspection library for Mark Linux.
//!
//! Provides bounded, pure-Rust inspection of APK containers:
//!
//! * ZIP central-directory, local-header, CRC-declaration, overlap, and
//!   size-bound validation (`apk::inspect_apk`);
//! * binary `AndroidManifest.xml` parsing for package identity, versions,
//!   SDK levels, label, permissions, and split metadata.
//! * offline APK Signature Scheme v2/v3 verification primitives
//!   (`signature`); the trust verdict is exposed through
//!   [`apk::ApkInfo::signature`].
//!
//! `flate2` is used to inflate the manifest entry only. Signature
//! verification uses an offline pure-Rust DER X.509 parser with `ring` and
//! `sha2`; no external network access is performed.

pub mod apk;
pub mod signature;
pub mod xapk;
