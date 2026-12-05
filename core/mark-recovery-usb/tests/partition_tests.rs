//! Partition tests for mark-recovery-usb.

use mark_recovery_usb::partition::{PartitionInfo, parse_size_string};
use std::path::Path;

#[test]
fn test_parse_size_string_kib() {
    assert_eq!(parse_size_string("100.0 KiB"), 102400);
    assert_eq!(parse_size_string("1 KiB"), 1024);
}

#[test]
fn test_parse_size_string_mib() {
    assert_eq!(parse_size_string("100.0 MiB"), 104857600);
    assert_eq!(parse_size_string("1 MiB"), 1048576);
}

#[test]
fn test_parse_size_string_gib() {
    assert_eq!(parse_size_string("4.0 GiB"), 4294967296);
    assert_eq!(parse_size_string("1 GiB"), 1073741824);
}

#[test]
fn test_parse_size_string_tib() {
    assert_eq!(parse_size_string("1.0 TiB"), 1099511627776);
}

#[test]
fn test_parse_size_string_invalid() {
    assert_eq!(parse_size_string("invalid"), 0);
    assert_eq!(parse_size_string("100"), 0);
    assert_eq!(parse_size_string(""), 0);
}

#[test]
fn test_partition_info_structure() {
    let part = PartitionInfo {
        number: 1,
        start: 2048,
        end: 206847,
        size: 104857600,
        code: "EF00".to_string(),
        name: "MARK-EFI".to_string(),
    };
    assert_eq!(part.number, 1);
    assert_eq!(part.code, "EF00");
    assert_eq!(part.name, "MARK-EFI");
}

// Note: Integration tests requiring sgdisk, loop devices, etc. are not included
// as they require root privileges and specific hardware. They would be run
// in a dedicated test environment.
