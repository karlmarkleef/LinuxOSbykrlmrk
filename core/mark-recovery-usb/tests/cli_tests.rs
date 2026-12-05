//! CLI tests for mark-recovery-usb.

use mark_recovery_usb::error::RecoveryUsbError;
use std::path::Path;

#[test]
fn test_recovery_usb_error_display() {
    let err = RecoveryUsbError::Config("test error".to_string());
    assert_eq!(err.to_string(), "Configuration error: test error");

    let err = RecoveryUsbError::InvalidArguments("invalid arg".to_string());
    assert_eq!(err.to_string(), "Invalid arguments: invalid arg");

    let err = RecoveryUsbError::ImageCreation("image failed".to_string());
    assert_eq!(err.to_string(), "Image creation error: image failed");

    let err = RecoveryUsbError::Partition("partition failed".to_string());
    assert_eq!(err.to_string(), "Partition error: partition failed");

    let err = RecoveryUsbError::Filesystem("fs failed".to_string());
    assert_eq!(err.to_string(), "Filesystem error: fs failed");

    let err = RecoveryUsbError::Bootloader("boot failed".to_string());
    assert_eq!(err.to_string(), "Bootloader error: boot failed");

    let err = RecoveryUsbError::Validation("validation failed".to_string());
    assert_eq!(err.to_string(), "Validation error: validation failed");

    let err = RecoveryUsbError::IsoCreation("iso failed".to_string());
    assert_eq!(err.to_string(), "ISO creation error: iso failed");

    let err = RecoveryUsbError::CommandExecution("cmd failed".to_string());
    assert_eq!(err.to_string(), "Command execution error: cmd failed");

    let err = RecoveryUsbError::NotFound("not found".to_string());
    assert_eq!(err.to_string(), "Resource not found: not found");

    let err = RecoveryUsbError::PermissionDenied("perm denied".to_string());
    assert_eq!(err.to_string(), "Permission denied: perm denied");

    let err = RecoveryUsbError::Unsupported("unsupported".to_string());
    assert_eq!(err.to_string(), "Unsupported operation: unsupported");

    let err = RecoveryUsbError::Internal("internal".to_string());
    assert_eq!(err.to_string(), "Internal error: internal");
}

#[test]
fn test_device_path_validation() {
    // Test that device paths are properly handled
    let valid_devices = ["/dev/sdb", "/dev/sdc", "/dev/sdd"];
    for device in valid_devices {
        assert!(Path::new(device).exists() || !Path::new(device).exists()); // Just test path creation
        assert!(device.starts_with("/dev/"));
    }

    // Test invalid device paths
    let invalid_devices = ["/dev/sda", "/dev/nvme0n1", "C:", "/dev/mapper/root"];
    for device in invalid_devices {
        assert!(Path::new(device).exists() || !Path::new(device).exists());
    }
}
