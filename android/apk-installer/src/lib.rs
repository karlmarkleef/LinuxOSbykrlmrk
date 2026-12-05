//! APK inspection library for Mark Linux.
//!
//! Provides pure-Rust APK ZIP central directory parsing to detect native
//! library entries per ABI. No external crates, no transitive runtime
//! dependencies.

pub mod apk;
