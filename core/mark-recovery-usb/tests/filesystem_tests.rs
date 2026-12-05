//! Filesystem tests for mark-recovery-usb.

use mark_recovery_usb::filesystem;
use std::path::Path;

#[test]
fn test_format_partition_path_loop_device() {
    let loop_dev = Path::new("/dev/loop0");
    let part_path = filesystem::format_partition_path(loop_dev, 1);
    assert_eq!(part_path, Path::new("/dev/loop0p1"));

    let part_path = filesystem::format_partition_path(loop_dev, 2);
    assert_eq!(part_path, Path::new("/dev/loop0p2"));
}

#[test]
fn test_format_partition_path_regular_device() {
    let dev = Path::new("/dev/sdb");
    let part_path = filesystem::format_partition_path(dev, 1);
    assert_eq!(part_path, Path::new("/dev/sdb1"));

    let part_path = filesystem::format_partition_path(dev, 2);
    assert_eq!(part_path, Path::new("/dev/sdb2"));
}

// Note: Tests requiring actual filesystem operations (mkfs, blkid, fsck, resize)
// are not included as they require root privileges and specific hardware.
// They would be run in a dedicated test environment with loop devices.
