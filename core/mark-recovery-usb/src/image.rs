//! Image file creation and management.

use crate::config::ImageConfig;
use crate::error::{RecoveryUsbError, RecoveryUsbResult};
use anyhow::Context;
use std::fs;
use std::path::Path;
use std::process::Command;
use tracing::{debug, info};

/// Create an image file of the specified size using dd (non-sparse, like manual test).
pub fn create_sparse_image(config: &crate::config::ImageConfig) -> RecoveryUsbResult<()> {
    let output_path = config.build_dir.join(format!("{}.img", config.name));

    // Ensure build directory exists
    fs::create_dir_all(&config.build_dir)
        .with_context(|| format!("Failed to create build directory: {:?}", config.build_dir))?;

    info!(
        "Creating image: {} ({} GB)",
        output_path.display(),
        config.size_gb
    );

    // Create image file using dd (non-sparse, like manual test that works)
    let output = Command::new("dd")
        .arg("if=/dev/zero")
        .arg(format!("of={}", output_path.display()))
        .arg("bs=1G")
        .arg(format!("count={}", config.size_gb))
        .output()
        .with_context(|| format!("Failed to execute dd for image creation: {:?}", output_path))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::ImageCreation(format!(
            "dd failed: {}",
            stderr
        )));
    }

    info!("✅ Image created: {}", output_path.display());

    Ok(())
}

/// Get the full path to the image file.
pub fn image_path(config: &ImageConfig) -> std::path::PathBuf {
    config.build_dir.join(format!("{}.img", config.name))
}

/// Get the full path to the compressed image file.
pub fn compressed_image_path(config: &ImageConfig) -> std::path::PathBuf {
    config.build_dir.join(format!("{}.img.xz", config.name))
}

/// Get the full path to the SHA256 checksum file.
pub fn sha256_path(config: &ImageConfig) -> std::path::PathBuf {
    config.build_dir.join(format!("{}.img.sha256", config.name))
}

/// Get the full path to the compressed SHA256 checksum file.
pub fn compressed_sha256_path(config: &ImageConfig) -> std::path::PathBuf {
    config
        .build_dir
        .join(format!("{}.img.xz.sha256", config.name))
}

/// Get the full path to the signature file.
pub fn signature_path(config: &ImageConfig) -> std::path::PathBuf {
    config.build_dir.join(format!("{}.img.sig", config.name))
}

/// Calculate SHA256 checksum of a file.
pub fn calculate_sha256(file_path: &Path) -> RecoveryUsbResult<String> {
    use sha2::{Digest, Sha256};

    let mut file = fs::File::open(file_path)
        .with_context(|| format!("Failed to open file for checksum: {:?}", file_path))?;

    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];

    loop {
        let bytes_read = std::io::Read::read(&mut file, &mut buffer)
            .with_context(|| format!("Failed to read file for checksum: {:?}", file_path))?;

        if bytes_read == 0 {
            break;
        }

        hasher.update(&buffer[..bytes_read]);
    }

    let hash = hasher.finalize();
    Ok(hex::encode(hash))
}

/// Generate SHA256 checksum file.
pub fn generate_sha256_file(config: &crate::config::ImageConfig) -> RecoveryUsbResult<()> {
    let image_file = image_path(config);
    let sha256_file = sha256_path(config);

    info!("Generating SHA256 checksum for: {}", image_file.display());

    let hash = calculate_sha256(&image_file)?;

    fs::write(
        &sha256_file,
        format!(
            "{}  {}\n",
            hash,
            image_file.file_name().unwrap().to_string_lossy()
        ),
    )
    .with_context(|| format!("Failed to write SHA256 file: {:?}", sha256_file))?;

    info!("✅ SHA256 checksum written to: {}", sha256_file.display());
    Ok(())
}

/// Generate SHA256 checksum for compressed file.
pub fn generate_compressed_sha256(config: &crate::config::ImageConfig) -> RecoveryUsbResult<()> {
    let compressed_file = compressed_image_path(config);
    let sha256_file = compressed_sha256_path(config);

    info!(
        "Generating SHA256 checksum for compressed file: {}",
        compressed_file.display()
    );

    let hash = calculate_sha256(&compressed_file)?;

    fs::write(
        &sha256_file,
        format!(
            "{}  {}\n",
            hash,
            compressed_file.file_name().unwrap().to_string_lossy()
        ),
    )
    .with_context(|| format!("Failed to write compressed SHA256 file: {:?}", sha256_file))?;

    info!(
        "✅ Compressed SHA256 checksum written to: {}",
        sha256_file.display()
    );
    Ok(())
}

/// Compress image file with xz.
pub fn compress_image(
    config: &crate::config::ImageConfig,
    output_config: &crate::config::OutputConfig,
) -> RecoveryUsbResult<()> {
    use std::process::Command;

    let image_file = image_path(config);
    let compressed_file = compressed_image_path(config);

    info!(
        "Compressing image with xz (level {})...",
        output_config.xz_level
    );

    let mut cmd = Command::new("xz");
    cmd.arg("-T0") // Use all threads
        .arg(format!("-{}", output_config.xz_level)) // Compression level
        .arg("-v") // Verbose
        .arg("-k") // Keep original
        .arg(&image_file);

    let output = cmd
        .output()
        .with_context(|| "Failed to execute xz command")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::CommandExecution(format!(
            "xz failed: {}",
            stderr
        )));
    }

    // Verify compressed file exists
    if !compressed_file.exists() {
        return Err(RecoveryUsbError::ImageCreation(
            "Compressed file not created".to_string(),
        ));
    }

    info!("✅ Image compressed: {}", compressed_file.display());
    Ok(())
}

/// Generate GPG signature.
pub fn generate_signature(
    config: &crate::config::ImageConfig,
    output_config: &crate::config::OutputConfig,
) -> RecoveryUsbResult<()> {
    use std::process::Command;

    if !output_config.gpg_sign {
        return Ok(());
    }

    let image_file = image_path(config);
    let sig_file = signature_path(config);

    info!("Generating GPG signature...");

    let mut cmd = Command::new("gpg");
    cmd.arg("--detach-sign")
        .arg("--armor")
        .arg("--output")
        .arg(&sig_file);

    if let Some(key_id) = &output_config.gpg_key_id {
        cmd.arg("--local-user").arg(key_id);
    }

    cmd.arg(&image_file);

    let output = cmd
        .output()
        .with_context(|| "Failed to execute gpg command")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::CommandExecution(format!(
            "gpg failed: {}",
            stderr
        )));
    }

    info!("✅ GPG signature written to: {}", sig_file.display());
    Ok(())
}

/// Create compressed archive (tar.xz) of the image.
pub fn create_archive(
    config: &crate::config::ImageConfig,
    output_config: &crate::config::OutputConfig,
) -> RecoveryUsbResult<()> {
    use std::process::Command;

    let image_file = image_path(config);
    let archive_file = config.build_dir.join(format!("{}.tar.xz", config.name));

    info!("Creating tar.xz archive...");

    let mut cmd = Command::new("tar");
    cmd.arg("-cJf")
        .arg(&archive_file)
        .arg("-C")
        .arg(&config.build_dir)
        .arg(image_file.file_name().unwrap());

    let output = cmd
        .output()
        .with_context(|| "Failed to execute tar command")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::CommandExecution(format!(
            "tar failed: {}",
            stderr
        )));
    }

    // Generate SHA256 for archive
    let archive_sha256 = config
        .build_dir
        .join(format!("{}.tar.xz.sha256", config.name));
    let hash = calculate_sha256(&archive_file)?;
    fs::write(
        &archive_sha256,
        format!(
            "{}  {}\n",
            hash,
            archive_file.file_name().unwrap().to_string_lossy()
        ),
    )
    .with_context(|| format!("Failed to write archive SHA256: {:?}", archive_sha256))?;

    info!("✅ Archive created: {}", archive_file.display());
    Ok(())
}
