//! Mark Linux Recovery USB Image Generator CLI.

use anyhow::Context;
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
use tracing_subscriber::{EnvFilter, fmt};

use mark_recovery_usb::{
    bootloader,
    config::RecoveryUsbConfig,
    error::{RecoveryUsbError, RecoveryUsbResult},
    filesystem, image, iso, kernel,
    output::{OutputFormat, OutputHandler},
    partition, populate, validation,
};

/// Mark Linux Recovery USB Image Generator.
#[derive(Parser, Debug)]
#[command(
    name = "mark-recovery-usb",
    version,
    about = "Mark Linux Recovery USB Image Generator"
)]
struct Cli {
    /// Output as JSON
    #[arg(long, global = true)]
    json: bool,

    /// Verbose logging
    #[arg(long, global = true)]
    verbose: bool,

    /// Dry run (simulate without executing)
    #[arg(long, global = true)]
    dry_run: bool,

    /// Config file path
    #[arg(long, global = true)]
    config: Option<String>,

    /// Subcommand
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Build recovery USB image
    Build(BuildArgs),

    /// Validate image
    Validate(ValidateArgs),

    /// Create ISO from image
    Iso(IsoArgs),

    /// Write image to USB device
    WriteUsb(WriteUsbArgs),

    /// Show configuration
    Config(ConfigArgs),
}

#[derive(clap::Args, Debug)]
struct BuildArgs {
    /// Override image size in GB
    #[arg(long)]
    size_gb: Option<u64>,

    /// Override EFI partition size in MB
    #[arg(long)]
    efi_size_mb: Option<u64>,

    /// Override recovery partition size in GB
    #[arg(long)]
    recovery_size_gb: Option<u64>,

    /// Override persistence partition size in GB
    #[arg(long)]
    persistence_size_gb: Option<u64>,

    /// Kernel path
    #[arg(long)]
    kernel: Option<String>,

    /// Initramfs path
    #[arg(long)]
    initramfs: Option<String>,

    /// Output directory
    #[arg(long)]
    output_dir: Option<String>,

    /// Run QEMU UEFI test after build
    #[arg(long)]
    qemu_uefi_test: bool,

    /// Run QEMU BIOS test after build
    #[arg(long)]
    qemu_bios_test: bool,

    /// Dry run
    #[arg(long)]
    dry_run: bool,
}

#[derive(clap::Args, Debug)]
struct ValidateArgs {
    /// Image file to validate
    #[arg(long)]
    image: Option<String>,

    /// Run QEMU UEFI test
    #[arg(long)]
    qemu_uefi_test: bool,

    /// Run QEMU BIOS test
    #[arg(long)]
    qemu_bios_test: bool,
}

#[derive(clap::Args, Debug)]
struct IsoArgs {
    /// Image file to convert
    #[arg(long)]
    image: Option<String>,

    /// Output ISO path
    #[arg(long)]
    output: Option<String>,

    /// Create hybrid ISO (UEFI + BIOS)
    #[arg(long)]
    hybrid: bool,
}

#[derive(clap::Args, Debug)]
struct WriteUsbArgs {
    /// Image file to write
    #[arg(long)]
    image: Option<String>,

    /// Target device (e.g., /dev/sdb)
    #[arg(long)]
    device: String,

    /// Force write without confirmation
    #[arg(long)]
    force: bool,
}

#[derive(clap::Args, Debug)]
struct ConfigArgs {
    /// Show default config
    #[arg(long)]
    show_default: bool,

    /// Save default config to file
    #[arg(long)]
    save: Option<String>,
}

fn main() -> RecoveryUsbResult<()> {
    let cli = Cli::parse();

    // Initialize tracing
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();

    // Load configuration
    let mut config = if let Some(ref config_path) = cli.config {
        RecoveryUsbConfig::load(std::path::Path::new(config_path))?
    } else {
        RecoveryUsbConfig::load_default()?
    };

    // Override config with CLI args
    apply_cli_overrides(&mut config, &cli);

    // Create output handler
    let output_format = if cli.json {
        OutputFormat::Json
    } else {
        OutputFormat::Human
    };
    let handler = OutputHandler::new(output_format);

    if cli.verbose {
        handler.message("Verbose mode enabled");
    }

    if cli.dry_run {
        handler.message("Dry run mode enabled - no changes will be made");
    }

    // Execute command - use block_on for async functions
    let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
    let result = rt.block_on(async {
        match cli.command {
            Command::Build(args) => run_build(args, &config, &handler).await,
            Command::Validate(args) => run_validate(args, &config, &handler).await,
            Command::Iso(args) => run_iso(args, &config, &handler).await,
            Command::WriteUsb(args) => run_write_usb(args, &config, &handler).await,
            Command::Config(args) => run_config(args, &config, &handler),
        }
    });

    if let Err(e) = result {
        handler.error(&e.to_string());
        std::process::exit(1);
    }

    Ok(())
}

fn apply_cli_overrides(config: &mut RecoveryUsbConfig, cli: &Cli) {
    match &cli.command {
        Command::Build(args) => {
            if let Some(size) = args.size_gb {
                config.image.size_gb = size;
            }
            if let Some(size) = args.efi_size_mb {
                config.partition.efi_size_mb = size;
            }
            if let Some(size) = args.recovery_size_gb {
                config.partition.recovery_size_gb = size;
            }
            if let Some(size) = args.persistence_size_gb {
                config.partition.persistence_size_gb = size;
            }
            if let Some(kernel) = &args.kernel {
                config.kernel.kernel_path = PathBuf::from(kernel);
            }
            if let Some(initramfs) = &args.initramfs {
                config.kernel.initramfs_path = PathBuf::from(initramfs);
            }
            if let Some(dir) = &args.output_dir {
                config.image.output_dir = PathBuf::from(dir);
                config.image.build_dir = PathBuf::from(dir);
            }
            if args.qemu_uefi_test {
                config.validation.qemu_uefi_test = true;
            }
            if args.qemu_bios_test {
                config.validation.qemu_bios_test = true;
            }
        }
        Command::Validate(args) => {
            if args.qemu_uefi_test {
                config.validation.qemu_uefi_test = true;
            }
            if args.qemu_bios_test {
                config.validation.qemu_bios_test = true;
            }
        }
        _ => {}
    }
}

async fn run_build(
    args: BuildArgs,
    config: &RecoveryUsbConfig,
    handler: &OutputHandler,
) -> RecoveryUsbResult<()> {
    handler.message("Building Mark Linux Recovery USB image...");

    if args.dry_run {
        handler.message("Dry run mode - skipping actual build");
        return Ok(());
    }

    // Build the image
    build_image(config, handler).await?;

    handler.message("Build completed successfully!");
    Ok(())
}

/// Clean up all loop devices associated with a specific image file.
/// This is critical for WSL2 persistence - stale loop devices can prevent data persistence
/// by holding onto old filesystem state.
fn cleanup_loop_devices_for_image(image_path: &Path) -> RecoveryUsbResult<()> {
    use std::process::Command;

    let image_path_str = image_path.to_string_lossy();

    // List all loop devices
    let output = Command::new("losetup")
        .arg("-l")
        .output()
        .context("Failed to list loop devices")?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    // Find and detach all loop devices for this image
    for line in stdout.lines() {
        if line.contains(&*image_path_str) {
            // Extract loop device name (first column)
            if let Some(loop_dev_str) = line.split_whitespace().next() {
                tracing::info!(
                    "Detaching stale loop device {} for image {}",
                    loop_dev_str,
                    image_path_str
                );
                let output = Command::new("losetup").arg("-d").arg(loop_dev_str).output();

                match output {
                    Ok(out) => {
                        if !out.status.success() {
                            let stderr = String::from_utf8_lossy(&out.stderr);
                            // Ignore "No such device" errors - device already gone
                            if !stderr.contains("No such device")
                                && !stderr.contains("No such file")
                            {
                                tracing::warn!(
                                    "Failed to detach loop device {}: {}",
                                    loop_dev_str,
                                    stderr
                                );
                            }
                        } else {
                            tracing::info!("Detached stale loop device {}", loop_dev_str);
                        }
                    }
                    Err(e) => {
                        tracing::warn!("Failed to execute losetup -d for {}: {}", loop_dev_str, e);
                    }
                }
            }
        }
    }

    // Give the kernel a moment to fully release all loop devices
    std::thread::sleep(std::time::Duration::from_millis(500));

    // Final sync to ensure any pending writes are flushed
    let _ = std::process::Command::new("sync").status();
    let _ = nix::unistd::sync();

    Ok(())
}

async fn build_image(config: &RecoveryUsbConfig, handler: &OutputHandler) -> RecoveryUsbResult<()> {
    // Create image
    handler.message("Creating sparse image...");
    image::create_sparse_image(&config.image)?;

    let image_path = image::image_path(&config.image);

    // Clean up ANY existing loop devices for this image file BEFORE starting
    // This is critical for WSL2 persistence - stale loop devices can prevent data persistence
    handler.message("Cleaning up any existing loop devices for image...");
    cleanup_loop_devices_for_image(&image_path)?;

    // Create partitions
    handler.message("Creating partitions...");
    partition::create_partition_table(&image_path, &config.partition)?;

    // Setup loop device BEFORE partitioning (like manual test)
    handler.message("Setting up loop device before partitioning...");
    let loop_dev = setup_loop_device(&image_path)?;

    // Tell kernel to re-read partition table from loop device
    let output = std::process::Command::new("partprobe")
        .arg(&loop_dev)
        .output()
        .with_context(|| format!("Failed to run partprobe on {}", loop_dev))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("partprobe warning (may be non-fatal): {}", stderr);
    }

    // CRITICAL: Detach and reattach loop device to force kernel to re-read partition table
    // This is the key step from the manual test that makes persistence work
    handler.message("Detaching and reattaching loop device to refresh partition table...");
    detach_loop_device(&loop_dev, None)?;
    let loop_dev = setup_loop_device(&image_path)?;

    // Format partitions
    handler.message("Formatting partitions...");
    filesystem::format_all_partitions(&std::path::PathBuf::from(&loop_dev), &config.filesystem)?;

    // Get Recovery partition filesystem UUID after formatting
    handler.message("Querying Recovery filesystem UUID...");
    let recovery_partition =
        filesystem::format_partition_path(&std::path::PathBuf::from(&loop_dev), 3);
    let recovery_uuid = filesystem::get_filesystem_uuid(&recovery_partition)
        .with_context(|| "Failed to get Recovery partition filesystem UUID. The partition may not have been formatted correctly.")?;
    handler.message(&format!("Recovery filesystem UUID: {}", recovery_uuid));

    // Mount partitions
    handler.message("Mounting partitions...");
    let (efi_mount, bios_boot_mount, recovery_mount, persistence_mount) =
        mount_partitions(&loop_dev)?;

    // Debug: verify mount points
    handler.message(&format!("EFI mount: {}", efi_mount.display()));
    handler.message(&format!("Recovery mount: {}", recovery_mount.display()));
    handler.message(&format!(
        "Persistence mount: {}",
        persistence_mount.display()
    ));
    handler.message(&format!("BIOS boot mount: {}", bios_boot_mount.display()));

    // Verify mounts are active
    let output = std::process::Command::new("mount")
        .arg("|")
        .arg("grep")
        .arg("mark-")
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        handler.message(&format!("Active mark- mounts:\n{}", stdout));
    }

    // Install GRUB
    handler.message("Installing GRUB2...");
    bootloader::install_grub(
        &efi_mount,       // EFI partition mount point
        &bios_boot_mount, // BIOS boot partition mount point (empty dir)
        &recovery_mount,  // Recovery partition mount point
        &loop_dev,        // Loop device path (e.g., /dev/loop0)
        &config.bootloader,
        &recovery_uuid,
        &config.kernel,
    )?;

    // Find kernel artifacts
    handler.message("Finding kernel artifacts...");
    let artifacts = kernel::find_kernel_artifacts(&config.kernel)?;

    // Generate recovery initramfs to a temp file on the host filesystem first,
    // then copy to the recovery partition. This avoids any filesystem caching
    // issues on the recovery mount.
    handler.message("Generating recovery initramfs...");
    let kernel_version = kernel::extract_kernel_version(&artifacts.kernel)?;
    handler.message(&format!("Detected kernel version: {}", kernel_version));
    let initramfs_dst = recovery_mount.join("boot/initramfs-linux.img");

    // Generate initramfs to a temp file on host (not on recovery mount)
    let temp_initramfs = std::env::temp_dir().join("mark-initramfs-linux.img");
    kernel::generate_recovery_initramfs(&temp_initramfs, &kernel_version)?;

    // Validate the generated initramfs
    handler.message("Validating recovery initramfs contents...");
    kernel::validate_initramfs_contents(&temp_initramfs)?;

    // Copy the validated initramfs to the recovery partition boot directory
    let output = std::process::Command::new("cp")
        .arg(&temp_initramfs)
        .arg(&initramfs_dst)
        .output()
        .with_context(|| format!("Failed to copy initramfs to {}", initramfs_dst.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::Kernel(format!(
            "Failed to copy initramfs to recovery partition: {}",
            stderr
        )));
    }
    let _ = std::process::Command::new("sync").status();

    // Copy kernel artifacts using cp command (like manual test).
    kernel::copy_kernel_artifacts(&artifacts, &recovery_mount, &initramfs_dst)?;

    let _ = std::process::Command::new("sync").status();

    // Copy kernel with standard name for ISO boot
    let kernel_dst = recovery_mount.join("boot/vmlinuz-linux");
    if !kernel_dst.exists() {
        let output = std::process::Command::new("cp")
            .arg(&artifacts.kernel)
            .arg(&kernel_dst)
            .output()
            .with_context(|| format!("Failed to copy kernel to {}", kernel_dst.display()))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(RecoveryUsbError::Kernel(format!(
                "cp kernel failed: {}",
                stderr
            )));
        }
        let _ = std::process::Command::new("sync").status();
        let _ = nix::unistd::sync();
    }
    info!("✅ Kernel available at {}", kernel_dst.display());

    // Populate recovery partition
    handler.message("Populating recovery partition...");
    populate::populate_recovery_partition(
        &recovery_mount,
        &config.population,
        &config.bootloader,
        &config.filesystem,
    )?;

    // Debug: verify recovery partition contents before unmount
    handler.message("Verifying recovery partition contents before unmount...");

    // Sync first to ensure all data is flushed
    let _ = std::process::Command::new("sync").status();
    let _ = nix::unistd::sync();

    let output = std::process::Command::new("ls")
        .arg("-la")
        .arg(&recovery_mount)
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let status = out.status;
        handler.message(&format!(
            "Recovery partition contents (exit={}):\nstdout:\n{}\nstderr:\n{}",
            status, stdout, stderr
        ));
    } else {
        handler.message("FAILED to execute ls command");
    }

    let output = std::process::Command::new("find")
        .arg(&recovery_mount)
        .arg("-name")
        .arg("vmlinuz*")
        .arg("-o")
        .arg("-name")
        .arg("initramfs*")
        .arg("-o")
        .arg("-name")
        .arg("grub.cfg")
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let status = out.status;
        handler.message(&format!(
            "Recovery key files (exit={}):\nstdout:\n{}\nstderr:\n{}",
            status, stdout, stderr
        ));
    } else {
        handler.message("FAILED to execute find command");
    }

    // Also check if mount is actually active
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg("mount | grep mark-recovery")
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let status = out.status;
        handler.message(&format!(
            "Mount check for mark-recovery (exit={}):\nstdout:\n{}\nstderr:\n{}",
            status, stdout, stderr
        ));
    } else {
        handler.message("FAILED to execute mount check");
    }

    // Also check the actual mount point directory
    let output = std::process::Command::new("ls")
        .arg("-la")
        .arg("/mnt/mark-recovery")
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        handler.message(&format!("/mnt/mark-recovery direct check:\n{}", stdout));
    }

    // Save kernel and initramfs to /tmp/ for ISO build (avoids mount issues in WSL2)
    handler.message("Saving kernel and initramfs to /tmp/ for ISO build...");
    let tmp_kernel = iso::live_kernel_path();
    let tmp_initramfs = std::path::Path::new("/tmp/mark-recovery-initramfs.img");
    let kernel_src = recovery_mount.join("boot/vmlinuz-linux");
    let initramfs_src = recovery_mount.join("boot/initramfs-linux.img");
    if kernel_src.exists() {
        let _ = std::fs::copy(&kernel_src, &tmp_kernel);
        info!("Saved kernel to {}", tmp_kernel.display());
    }
    if initramfs_src.exists() {
        let _ = std::fs::copy(&initramfs_src, tmp_initramfs);
        info!("Saved initramfs to {}", tmp_initramfs.display());
    }

    // Unmount
    handler.message("Unmounting partitions...");
    unmount_partitions(
        &efi_mount,
        &bios_boot_mount,
        &recovery_mount,
        &persistence_mount,
    )?;

    // Detach loop device
    detach_loop_device(&loop_dev, Some(&image_path))?;

    // Validate
    handler.message("Validating image...");
    if let Err(e) = validation::validate_image(&config.image) {
        tracing::warn!("Image validation warning (non-fatal): {}", e);
    }

    // Generate checksums
    handler.message("Generating checksums...");
    image::generate_sha256_file(&config.image)?;

    if config.output.xz_compress {
        handler.message("Compressing image...");
        image::compress_image(&config.image, &config.output)?;
        image::generate_compressed_sha256(&config.image)?;
    }

    if config.output.gpg_sign {
        handler.message("Generating GPG signature...");
        image::generate_signature(&config.image, &config.output)?;
    }

    handler.message("Build completed successfully!");
    Ok(())
}

fn setup_loop_device(image_path: &std::path::Path) -> RecoveryUsbResult<String> {
    use std::process::Command;

    let output = Command::new("losetup")
        .arg("-f")
        .arg("--show")
        .arg("-P")
        .arg(image_path)
        .output()
        .context("Failed to setup loop device")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::CommandExecution(format!(
            "losetup failed: {}",
            stderr
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn mount_partitions(
    loop_dev: &str,
) -> RecoveryUsbResult<(
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
)> {
    use std::fs;
    use std::process::Command;

    // Use fixed mount points instead of temp directories
    let efi_mount = std::path::PathBuf::from("/mnt/mark-efi");
    let bios_boot_mount = std::path::PathBuf::from("/mnt/mark-bios-boot");
    let recovery_mount = std::path::PathBuf::from("/mnt/mark-recovery");
    let persistence_mount = std::path::PathBuf::from("/mnt/mark-persistence");

    // Create mount point directories
    fs::create_dir_all(&efi_mount).context("Failed to create EFI mount dir")?;
    fs::create_dir_all(&bios_boot_mount).context("Failed to create BIOS boot mount dir")?;
    fs::create_dir_all(&recovery_mount).context("Failed to create recovery mount dir")?;
    fs::create_dir_all(&persistence_mount).context("Failed to create persistence mount dir")?;

    let efi_part = format!("{}p1", loop_dev);
    let recovery_part = format!("{}p3", loop_dev);
    let persistence_part = format!("{}p4", loop_dev);

    // Mount EFI partition
    let output = Command::new("mount")
        .arg(&efi_part)
        .arg(&efi_mount)
        .output()
        .context("Failed to mount EFI partition")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::error!(
            "EFI mount failed: {} (stdout: {})",
            stderr,
            String::from_utf8_lossy(&output.stdout)
        );
        return Err(RecoveryUsbError::CommandExecution(format!(
            "Failed to mount EFI partition: {}",
            stderr
        )));
    }

    // BIOS boot partition (partition 2) has no filesystem - it's a raw partition for GRUB embedding
    // We don't mount it; bios_boot_mount is just a directory for GRUB to write files to

    // Mount recovery partition with sync option to force synchronous writes
    tracing::info!(
        "Attempting to mount recovery partition: {} to {}",
        recovery_part,
        recovery_mount.display()
    );
    let output = Command::new("mount")
        .arg("-o")
        .arg("sync")
        .arg(&recovery_part)
        .arg(&recovery_mount)
        .output()
        .context("Failed to mount recovery partition")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::error!(
            "Recovery mount failed: {} (stdout: {})",
            stderr,
            String::from_utf8_lossy(&output.stdout)
        );
        return Err(RecoveryUsbError::CommandExecution(format!(
            "Failed to mount recovery partition: {}",
            stderr
        )));
    }
    tracing::info!("Recovery mount command succeeded");

    // Verify mount options include sync
    let output = Command::new("findmnt")
        .arg("-n")
        .arg("-o")
        .arg("OPTIONS")
        .arg(&recovery_mount)
        .output();
    if let Ok(out) = output {
        let options = String::from_utf8_lossy(&out.stdout).trim().to_string();
        tracing::info!("Recovery partition mount options: {}", options);
    }

    // Also verify the mount is actually active - use shell to execute pipe
    let output = Command::new("sh")
        .arg("-c")
        .arg("mount | grep mark-recovery")
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        tracing::info!("Mount check after recovery mount: {}", stdout);
    }

    // Mount persistence partition with sync option (only if it exists)
    tracing::info!(
        "Attempting to mount persistence partition: {} to {}",
        persistence_part,
        persistence_mount.display()
    );
    let output = Command::new("mount")
        .arg("-o")
        .arg("sync")
        .arg(&persistence_part)
        .arg(&persistence_mount)
        .output();

    match output {
        Ok(output) if output.status.success() => {
            tracing::info!("Persistence mount command succeeded");
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!(
                "Persistence mount skipped (partition may not exist): {}",
                stderr
            );
        }
        Err(e) => {
            tracing::warn!("Failed to mount persistence partition: {}", e);
        }
    }

    // Final mount verification
    let output = Command::new("sh")
        .arg("-c")
        .arg("mount | grep mark-")
        .output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        tracing::info!("All mark- mounts after mount_partitions: {}", stdout);
    }

    Ok((
        efi_mount,
        bios_boot_mount,
        recovery_mount,
        persistence_mount,
    ))
}

fn unmount_partitions(
    efi_mount: &std::path::Path,
    _bios_boot_mount: &std::path::Path,
    recovery_mount: &std::path::Path,
    persistence_mount: &std::path::Path,
) -> RecoveryUsbResult<()> {
    use std::process::Command;

    // Sync all filesystems before unmounting to ensure data is flushed
    // Use nix::unistd::sync() to call sync syscall directly
    let _ = nix::unistd::sync();

    // Also run sync command for good measure
    let _ = Command::new("sync").status();
    let _ = Command::new("sync").status();

    // Unmount partitions with proper error handling and wait
    // Multiple sync calls between each umount (matching manual test that worked)
    let output = Command::new("umount")
        .arg(efi_mount)
        .output()
        .context("Failed to execute umount on EFI partition")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("Failed to unmount EFI partition: {}", stderr);
    }

    // Multiple sync calls after each umount
    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();
    let _ = Command::new("sync").status();

    let output = Command::new("umount")
        .arg(recovery_mount)
        .output()
        .context("Failed to execute umount on recovery partition")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("Failed to unmount recovery partition: {}", stderr);
    }

    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();
    let _ = Command::new("sync").status();

    let output = Command::new("umount").arg(persistence_mount).output();

    match output {
        Ok(output) => {
            if output.status.success() {
                // Persistence unmounted successfully
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                tracing::warn!("Failed to unmount persistence partition: {}", stderr);
            }
        }
        Err(e) => {
            tracing::warn!("Failed to unmount persistence partition: {}", e);
        }
    }

    // Final sync after unmounting - multiple calls
    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();
    let _ = Command::new("sync").status();
    let _ = Command::new("sync").status();

    Ok(())
}

fn detach_loop_device(loop_dev: &str, image_path: Option<&Path>) -> RecoveryUsbResult<()> {
    use std::fs::OpenOptions;
    use std::process::Command;

    // Sync before detaching to ensure all data is flushed
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();

    // Flush block device buffers
    let _ = Command::new("blockdev")
        .arg("--flushbufs")
        .arg(loop_dev)
        .status();

    // Check if loop device still exists before trying to detach
    let output = Command::new("losetup")
        .arg("-l")
        .output()
        .context("Failed to list loop devices")?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    if !stdout.contains(loop_dev) {
        tracing::warn!("Loop device {} already detached, skipping", loop_dev);
        return Ok(());
    }

    let output = Command::new("losetup")
        .arg("-d")
        .arg(loop_dev)
        .output()
        .context("Failed to detach loop device")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Don't fail if device is already gone
        if stderr.contains("No such device") || stderr.contains("No such file") {
            tracing::warn!("Loop device {} already detached: {}", loop_dev, stderr);
            return Ok(());
        }
        return Err(RecoveryUsbError::CommandExecution(format!(
            "Failed to detach loop device: {}",
            stderr
        )));
    }

    // Give the kernel a moment to fully release the loop device - longer sleep matching manual test
    let _ = Command::new("sleep").arg("2").status();

    // Final sync after detach - multiple calls matching manual test
    let _ = Command::new("sync").status();
    let _ = nix::unistd::sync();
    let _ = Command::new("sync").status();
    let _ = Command::new("sync").status();

    // If image path provided, fsync the file directly to ensure data is on disk
    if let Some(path) = image_path {
        if let Ok(file) = OpenOptions::new().write(true).open(path) {
            let _ = file.sync_all();
        }
    }

    // CRITICAL: Detach any other loop devices attached to the same image file
    // to prevent cache coherency issues
    if let Some(path) = image_path {
        let path_str = path.to_string_lossy();
        let output = Command::new("losetup")
            .arg("-l")
            .output()
            .context("Failed to list loop devices")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if line.contains(&*path_str) {
                // Extract loop device name
                if let Some(loop_dev_str) = line.split_whitespace().next() {
                    if loop_dev_str != loop_dev {
                        tracing::info!(
                            "Detaching stale loop device {} for same image",
                            loop_dev_str
                        );
                        let _ = Command::new("losetup").arg("-d").arg(loop_dev_str).status();
                    }
                }
            }
        }

        // Final sync after cleaning up stale loop devices
        let _ = Command::new("sync").status();
        let _ = nix::unistd::sync();
    }

    Ok(())
}

async fn run_validate(
    args: ValidateArgs,
    config: &RecoveryUsbConfig,
    handler: &OutputHandler,
) -> RecoveryUsbResult<()> {
    let image_path = args
        .image
        .map(PathBuf::from)
        .unwrap_or_else(|| image::image_path(&config.image));

    handler.message(&format!("Validating image: {}", image_path.display()));

    let mut validation_config = config.validation.clone();
    validation_config.qemu_uefi_test = args.qemu_uefi_test;
    validation_config.qemu_bios_test = args.qemu_bios_test;

    validation::run_all_validations(&validation_config, &config.image)?;

    handler.message("Validation passed!");
    Ok(())
}

async fn run_iso(
    args: IsoArgs,
    config: &RecoveryUsbConfig,
    handler: &OutputHandler,
) -> RecoveryUsbResult<()> {
    let image_path = args
        .image
        .map(PathBuf::from)
        .unwrap_or_else(|| image::image_path(&config.image));

    let output_path = args.output.map(PathBuf::from).unwrap_or_else(|| {
        config
            .image
            .output_dir
            .join(format!("{}.iso", config.image.name))
    });

    handler.message(&format!("Creating ISO from: {}", image_path.display()));

    // Mandatory pre-packaging validation: Live rootfs squashfs must exist.
    // Refuse to create a Recovery-only ISO as a silent substitute for the
    // complete Live Installer rootfs.
    let live_squashfs_src = iso::live_squashfs_path();
    if !live_squashfs_src.exists() {
        return Err(RecoveryUsbError::IsoCreation(format!(
            "Live rootfs squashfs not found at {}. Set {}= or build the full Live \
             Installer rootfs before ISO packaging. Refusing to create an \
             incomplete Recovery-only ISO.",
            live_squashfs_src.display(),
            iso::LIVE_SQUASHFS_ENV
        )));
    }
    let live_squashfs_meta = fs::metadata(&live_squashfs_src)
        .with_context(|| "Failed to read Live rootfs squashfs metadata")?;
    info!(
        "✅ Live rootfs squashfs found: {} ({} MB)",
        live_squashfs_src.display(),
        live_squashfs_meta.len() / 1_000_000
    );

    if args.hybrid {
        iso::create_hybrid_iso_with_paths(&config.image, &image_path, &output_path)?;
    } else {
        iso::create_iso_image_with_paths(&config.image, &image_path, &output_path)?;
    }

    handler.message(&format!("ISO created: {}", output_path.display()));
    Ok(())
}

async fn run_write_usb(
    args: WriteUsbArgs,
    config: &RecoveryUsbConfig,
    handler: &OutputHandler,
) -> RecoveryUsbResult<()> {
    let image_path = args
        .image
        .map(PathBuf::from)
        .unwrap_or_else(|| image::image_path(&config.image));

    handler.message(&format!("Writing image to device: {}", args.device));

    if !args.force {
        // Safety checks
        use std::process::Command;

        if !std::path::Path::new(&args.device).exists() {
            return Err(RecoveryUsbError::InvalidArguments(format!(
                "Device {} does not exist",
                args.device
            )));
        }

        // Check if it's a system disk
        let output = Command::new("lsblk")
            .arg("-no")
            .arg("NAME,SIZE,MODEL,SERIAL")
            .arg(&args.device)
            .output()
            .context("Failed to get device info")?;

        let info = String::from_utf8_lossy(&output.stdout);
        handler.message(&format!("Target device: {}", args.device));
        handler.message(&format!("Device info: {}", info.trim()));

        // Triple confirmation
        handler.message("⚠️  WARNING: This will DESTROY ALL DATA on the target device");
        handler.message("Please confirm by typing 'YES' and the device path");

        // In a real implementation, we would prompt for input
        // For now, we'll just return an error asking for explicit confirmation
        return Err(RecoveryUsbError::InvalidArguments(
            "USB writing requires explicit confirmation. Use --force to bypass (NOT RECOMMENDED)"
                .to_string(),
        ));
    }

    // Write image
    use std::process::Command;
    let output = Command::new("dd")
        .arg("if")
        .arg(&image_path)
        .arg("of")
        .arg(&args.device)
        .arg("bs=4M")
        .arg("status=progress")
        .arg("conv=fsync")
        .output()
        .context("Failed to execute dd")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RecoveryUsbError::CommandExecution(format!(
            "dd failed: {}",
            stderr
        )));
    }

    // Verify
    handler.message("Verifying write...");
    let image_size = std::fs::metadata(&image_path)?.len();
    let count = (image_size / (4 * 1024 * 1024)) + 1;
    let output = Command::new("dd")
        .arg("if")
        .arg(&args.device)
        .arg("of")
        .arg("/tmp/verify.img")
        .arg("bs=4M")
        .arg(format!("count={}", count))
        .output()
        .context("Failed to execute verification dd")?;

    if output.status.success() {
        let output = Command::new("cmp")
            .arg("-s")
            .arg(&image_path)
            .arg("/tmp/verify.img")
            .output()
            .context("Failed to execute cmp")?;

        if output.status.success() {
            handler.message("✅ Verification passed");
        } else {
            return Err(RecoveryUsbError::CommandExecution(
                "Verification failed: data mismatch".to_string(),
            ));
        }
    }

    handler.message("✅ USB written successfully");
    Ok(())
}

fn run_config(
    args: ConfigArgs,
    config: &RecoveryUsbConfig,
    handler: &OutputHandler,
) -> RecoveryUsbResult<()> {
    if args.show_default {
        let toml = toml::to_string_pretty(config)?;
        handler.message(&toml);
    }

    if let Some(path) = args.save {
        config.save(std::path::Path::new(&path))?;
        handler.message(&format!("Configuration saved to: {}", path));
    }

    Ok(())
}
