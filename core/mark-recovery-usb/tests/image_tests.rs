//! Image tests for mark-recovery-usb.

use mark_recovery_usb::config::{ImageConfig, OutputConfig};
use mark_recovery_usb::image;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn test_image_path_generation() {
    let config = ImageConfig {
        name: "test-image".to_string(),
        build_dir: Path::new("/tmp/build").to_path_buf(),
        ..Default::default()
    };

    let img_path = image::image_path(&config);
    assert_eq!(img_path, Path::new("/tmp/build/test-image.img"));

    let compressed_path = image::compressed_image_path(&config);
    assert_eq!(compressed_path, Path::new("/tmp/build/test-image.img.xz"));

    let sha256_path = image::sha256_path(&config);
    assert_eq!(sha256_path, Path::new("/tmp/build/test-image.img.sha256"));

    let compressed_sha256_path = image::compressed_sha256_path(&config);
    assert_eq!(
        compressed_sha256_path,
        Path::new("/tmp/build/test-image.img.xz.sha256")
    );

    let sig_path = image::signature_path(&config);
    assert_eq!(sig_path, Path::new("/tmp/build/test-image.img.sig"));
}

#[test]
fn test_sha256_calculation() {
    let temp_dir = tempdir().unwrap();
    let test_file = temp_dir.path().join("test.bin");
    fs::write(&test_file, b"Hello, World!").unwrap();

    let hash = image::calculate_sha256(&test_file).unwrap();
    assert_eq!(
        hash,
        "dffd6021bb2bd5b0af676290809ec3a53191dd81c7f70a4b28688a362182986f"
    );
}

#[test]
fn test_sha256_file_generation() {
    let temp_dir = tempdir().unwrap();
    let test_file = temp_dir.path().join("test.img");
    fs::write(&test_file, b"Test image content").unwrap();

    let config = ImageConfig {
        name: "test".to_string(),
        build_dir: temp_dir.path().to_path_buf(),
        ..Default::default()
    };

    // Manually create the image file for testing
    let img_path = config.build_dir.join("test.img");
    fs::write(&img_path, b"Test image content").unwrap();

    // Generate SHA256
    let hash = image::calculate_sha256(&img_path).unwrap();
    let sha256_file = config.build_dir.join("test.img.sha256");
    fs::write(
        &sha256_file,
        format!(
            "{}  {}\n",
            hash,
            img_path.file_name().unwrap().to_string_lossy()
        ),
    )
    .unwrap();

    // Verify the file was created
    assert!(sha256_file.exists());
    let content = fs::read_to_string(&sha256_file).unwrap();
    assert!(content.contains(&hash));
}

#[test]
fn test_output_config_defaults() {
    let config = OutputConfig::default();
    assert!(config.sha256);
    assert!(config.xz_compress);
    assert_eq!(config.xz_level, 9);
    assert_eq!(config.xz_threads, 0);
    assert!(!config.gpg_sign);
    assert!(config.gpg_key_id.is_none());
}

#[test]
fn test_image_size_calculation() {
    let config = ImageConfig {
        size_gb: 8,
        ..Default::default()
    };

    let size_bytes = config.size_gb * 1024 * 1024 * 1024;
    assert_eq!(size_bytes, 8_589_934_592); // 8 GiB in bytes
}

#[test]
fn test_archive_path_generation() {
    let config = ImageConfig {
        name: "recovery".to_string(),
        build_dir: Path::new("/tmp/build").to_path_buf(),
        ..Default::default()
    };

    let archive_file = config.build_dir.join(format!("{}.tar.xz", config.name));
    assert_eq!(archive_file, Path::new("/tmp/build/recovery.tar.xz"));
}
