//! Configuration for the Recovery USB generator.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Main configuration for Recovery USB generation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryUsbConfig {
    /// Image configuration
    #[serde(default)]
    pub image: ImageConfig,

    /// Partition configuration
    #[serde(default)]
    pub partition: PartitionConfig,

    /// Filesystem configuration
    #[serde(default)]
    pub filesystem: FilesystemConfig,

    /// Bootloader configuration
    #[serde(default)]
    pub bootloader: BootloaderConfig,

    /// Kernel configuration
    #[serde(default)]
    pub kernel: KernelConfig,

    /// Population configuration
    #[serde(default)]
    pub population: PopulationConfig,

    /// Validation configuration
    #[serde(default)]
    pub validation: ValidationConfig,

    /// Output configuration
    #[serde(default)]
    pub output: OutputConfig,
}

impl Default for RecoveryUsbConfig {
    fn default() -> Self {
        Self {
            image: ImageConfig::default(),
            partition: PartitionConfig::default(),
            filesystem: FilesystemConfig::default(),
            bootloader: BootloaderConfig::default(),
            kernel: KernelConfig::default(),
            population: PopulationConfig::default(),
            validation: ValidationConfig::default(),
            output: OutputConfig::default(),
        }
    }
}

/// Image configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageConfig {
    /// Output image size in GB
    #[serde(default = "default_image_size_gb")]
    pub size_gb: u64,

    /// Output image name (without extension)
    #[serde(default = "default_image_name")]
    pub name: String,

    /// Build directory
    #[serde(default = "default_build_dir")]
    pub build_dir: PathBuf,

    /// Output directory
    #[serde(default = "default_output_dir")]
    pub output_dir: PathBuf,
}

fn default_image_size_gb() -> u64 {
    8
}
fn default_image_name() -> String {
    "mark-recovery".to_string()
}
fn default_build_dir() -> PathBuf {
    PathBuf::from("build/recovery-usb")
}
fn default_output_dir() -> PathBuf {
    PathBuf::from("dist")
}

impl Default for ImageConfig {
    fn default() -> Self {
        Self {
            size_gb: default_image_size_gb(),
            name: default_image_name(),
            build_dir: default_build_dir(),
            output_dir: default_output_dir(),
        }
    }
}

/// Partition configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionConfig {
    /// EFI partition size in MB
    #[serde(default = "default_efi_size_mb")]
    pub efi_size_mb: u64,

    /// BIOS boot partition size in MB (for GPT BIOS boot)
    #[serde(default = "default_bios_boot_size_mb")]
    pub bios_boot_size_mb: u64,

    /// Recovery partition size in GB
    #[serde(default = "default_recovery_size_gb")]
    pub recovery_size_gb: u64,

    /// Persistence partition size in GB (0 = auto/remaining)
    #[serde(default = "default_persistence_size_gb")]
    pub persistence_size_gb: u64,
}

fn default_efi_size_mb() -> u64 {
    100
}
fn default_bios_boot_size_mb() -> u64 {
    1
}
fn default_recovery_size_gb() -> u64 {
    4
}
fn default_persistence_size_gb() -> u64 {
    0
}

impl Default for PartitionConfig {
    fn default() -> Self {
        Self {
            efi_size_mb: default_efi_size_mb(),
            bios_boot_size_mb: default_bios_boot_size_mb(),
            recovery_size_gb: default_recovery_size_gb(),
            persistence_size_gb: default_persistence_size_gb(),
        }
    }
}

/// Filesystem configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilesystemConfig {
    /// EFI filesystem type
    #[serde(default = "default_efi_fs")]
    pub efi_fs: String,

    /// Recovery filesystem type
    #[serde(default = "default_recovery_fs")]
    pub recovery_fs: String,

    /// Persistence filesystem type
    #[serde(default = "default_persistence_fs")]
    pub persistence_fs: String,

    /// EFI partition label
    #[serde(default = "default_efi_label")]
    pub efi_label: String,

    /// Recovery partition label
    #[serde(default = "default_recovery_label")]
    pub recovery_label: String,

    /// Persistence partition label
    #[serde(default = "default_persistence_label")]
    pub persistence_label: String,
}

fn default_efi_fs() -> String {
    "fat32".to_string()
}
fn default_recovery_fs() -> String {
    "ext4".to_string()
}
fn default_persistence_fs() -> String {
    "ext4".to_string()
}
fn default_efi_label() -> String {
    "MARK-EFI".to_string()
}
fn default_recovery_label() -> String {
    "MARK-RECOVERY".to_string()
}
fn default_persistence_label() -> String {
    "MARK-PERSISTENCE".to_string()
}

impl Default for FilesystemConfig {
    fn default() -> Self {
        Self {
            efi_fs: default_efi_fs(),
            recovery_fs: default_recovery_fs(),
            persistence_fs: default_persistence_fs(),
            efi_label: default_efi_label(),
            recovery_label: default_recovery_label(),
            persistence_label: default_persistence_label(),
        }
    }
}

/// Bootloader configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootloaderConfig {
    /// GRUB EFI target
    #[serde(default = "default_grub_efi_target")]
    pub grub_efi_target: String,

    /// GRUB BIOS target
    #[serde(default = "default_grub_bios_target")]
    pub grub_bios_target: String,

    /// GRUB modules for EFI
    #[serde(default = "default_grub_efi_modules")]
    pub grub_efi_modules: Vec<String>,

    /// GRUB modules for BIOS
    #[serde(default = "default_grub_bios_modules")]
    pub grub_bios_modules: Vec<String>,

    /// GRUB timeout in seconds
    #[serde(default = "default_grub_timeout")]
    pub timeout: u32,

    /// GRUB default entry
    #[serde(default = "default_grub_default")]
    pub default_entry: u32,

    /// GRUB theme
    #[serde(default)]
    pub theme: Option<String>,
}

fn default_grub_efi_target() -> String {
    "x86_64-efi".to_string()
}
fn default_grub_bios_target() -> String {
    "i386-pc".to_string()
}
fn default_grub_efi_modules() -> Vec<String> {
    vec![
        "part_gpt".to_string(),
        "part_msdos".to_string(),
        "fat".to_string(),
        "ext2".to_string(),
        "normal".to_string(),
        "configfile".to_string(),
        "linux".to_string(),
        "loopback".to_string(),
        "search".to_string(),
        "search_fs_uuid".to_string(),
        "search_label".to_string(),
        "search_fs_file".to_string(),
        "gzio".to_string(),
        "gfxterm".to_string(),
        "font".to_string(),
        "png".to_string(),
    ]
}
fn default_grub_bios_modules() -> Vec<String> {
    default_grub_efi_modules()
}
fn default_grub_timeout() -> u32 {
    10
}
fn default_grub_default() -> u32 {
    0
}

impl Default for BootloaderConfig {
    fn default() -> Self {
        Self {
            grub_efi_target: default_grub_efi_target(),
            grub_bios_target: default_grub_bios_target(),
            grub_efi_modules: default_grub_efi_modules(),
            grub_bios_modules: default_grub_bios_modules(),
            timeout: default_grub_timeout(),
            default_entry: default_grub_default(),
            theme: None,
        }
    }
}

/// Kernel configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelConfig {
    /// Recovery kernel path
    #[serde(default = "default_kernel_path")]
    pub kernel_path: PathBuf,

    /// Recovery initramfs path
    #[serde(default = "default_initramfs_path")]
    pub initramfs_path: PathBuf,

    /// Kernel command line parameters
    #[serde(default = "default_kernel_cmdline")]
    pub cmdline: String,

    /// Debug kernel command line
    #[serde(default = "default_debug_cmdline")]
    pub debug_cmdline: String,

    /// Memtest86+ path
    #[serde(default = "default_memtest_path")]
    pub memtest_path: PathBuf,
}

fn default_kernel_path() -> PathBuf {
    PathBuf::from("/boot/vmlinuz-linux-recovery")
}
fn default_initramfs_path() -> PathBuf {
    PathBuf::from("/boot/initramfs-linux-recovery.img")
}
fn default_kernel_cmdline() -> String {
    "recovery=1 root=UUID=RECOVERY_UUID rw rootflags=defaults,noatime quiet loglevel=3".to_string()
}
fn default_debug_cmdline() -> String {
    "recovery=1 root=UUID=RECOVERY_UUID rw rootflags=defaults,noatime loglevel=7 debug".to_string()
}
fn default_memtest_path() -> PathBuf {
    PathBuf::from("/boot/memtest86+")
}

impl Default for KernelConfig {
    fn default() -> Self {
        Self {
            kernel_path: default_kernel_path(),
            initramfs_path: default_initramfs_path(),
            cmdline: default_kernel_cmdline(),
            debug_cmdline: default_debug_cmdline(),
            memtest_path: default_memtest_path(),
        }
    }
}

/// Population configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PopulationConfig {
    /// Binaries to install
    #[serde(default = "default_binaries")]
    pub binaries: Vec<String>,

    /// Libraries to copy
    #[serde(default = "default_libraries")]
    pub libraries: Vec<String>,

    /// Recovery scripts to install
    #[serde(default = "default_scripts")]
    pub scripts: Vec<String>,

    /// Documentation directory
    #[serde(default = "default_doc_dir")]
    pub doc_dir: PathBuf,

    /// GRUB font path
    #[serde(default = "default_grub_font")]
    pub grub_font: PathBuf,

    /// Memtest86+ path
    #[serde(default = "default_memtest_path_populate")]
    pub memtest_path: PathBuf,
}

fn default_binaries() -> Vec<String> {
    vec![
        "lvm".to_string(),
        "lvconvert".to_string(),
        "lvchange".to_string(),
        "lvs".to_string(),
        "vgs".to_string(),
        "pvs".to_string(),
        "pvscan".to_string(),
        "vgscan".to_string(),
        "lvscan".to_string(),
        "fsck.ext4".to_string(),
        "resize2fs".to_string(),
        "dumpe2fs".to_string(),
        "tune2fs".to_string(),
        "e2fsck".to_string(),
        "restic".to_string(),
        "jq".to_string(),
        "bash".to_string(),
        "sh".to_string(),
        "dash".to_string(),
        "mount".to_string(),
        "umount".to_string(),
        "findmnt".to_string(),
        "mountpoint".to_string(),
        "lsblk".to_string(),
        "blkid".to_string(),
        "blockdev".to_string(),
        "cp".to_string(),
        "mv".to_string(),
        "rm".to_string(),
        "cat".to_string(),
        "grep".to_string(),
        "sed".to_string(),
        "awk".to_string(),
        "find".to_string(),
        "sort".to_string(),
        "tar".to_string(),
        "gzip".to_string(),
        "gunzip".to_string(),
        "xz".to_string(),
        "unxz".to_string(),
        "mkdir".to_string(),
        "rmdir".to_string(),
        "ln".to_string(),
        "chmod".to_string(),
        "chown".to_string(),
        "chgrp".to_string(),
        "sync".to_string(),
        "sleep".to_string(),
        "date".to_string(),
        "hostname".to_string(),
        "ip".to_string(),
        "ss".to_string(),
        "ping".to_string(),
        "nslookup".to_string(),
        "dig".to_string(),
        "curl".to_string(),
        "wget".to_string(),
        "systemctl".to_string(),
        "systemd-analyze".to_string(),
        "journalctl".to_string(),
        "loginctl".to_string(),
        "cryptsetup".to_string(),
        "cryptsetup-ssh".to_string(),
    ]
}

fn default_libraries() -> Vec<String> {
    vec![
        "libc.so.6".to_string(),
        "libdevmapper.so.1.02".to_string(),
        "libuuid.so.1".to_string(),
        "libblkid.so.1".to_string(),
        "libpthread.so.0".to_string(),
        "libdl.so.2".to_string(),
        "librt.so.1".to_string(),
        "libm.so.6".to_string(),
        "libcrypt.so.1".to_string(),
        "libselinux.so.1".to_string(),
        "libpcre2-8.so.0".to_string(),
        "liblzma.so.5".to_string(),
        "libz.so.1".to_string(),
        "liblz4.so.1".to_string(),
        "libzstd.so.1".to_string(),
        "libgcc_s.so.1".to_string(),
        "libstdc++.so.6".to_string(),
        "libbz2.so.1".to_string(),
        "libcap.so.2".to_string(),
        "libattr.so.1".to_string(),
        "libacl.so.1".to_string(),
        "libudev.so.1".to_string(),
        "libkmod.so.2".to_string(),
        "libmount.so.1".to_string(),
        "libsmartcols.so.1".to_string(),
        "libfdisk.so.1".to_string(),
        "libparted.so.2".to_string(),
        "libtinfo.so.6".to_string(),
        "libreadline.so.8".to_string(),
        "libhistory.so.8".to_string(),
        "libncursesw.so.6".to_string(),
    ]
}

fn default_scripts() -> Vec<String> {
    vec![
        "setup.sh".to_string(),
        "rollback.sh".to_string(),
        "diagnose.sh".to_string(),
        "backup-restore.sh".to_string(),
        "export-metadata.sh".to_string(),
    ]
}

fn default_doc_dir() -> PathBuf {
    PathBuf::from("docs")
}
fn default_grub_font() -> PathBuf {
    PathBuf::from("/usr/share/grub/unicode.pf2")
}
fn default_memtest_path_populate() -> PathBuf {
    PathBuf::from("/boot/memtest86+")
}

impl Default for PopulationConfig {
    fn default() -> Self {
        Self {
            binaries: default_binaries(),
            libraries: default_libraries(),
            scripts: default_scripts(),
            doc_dir: default_doc_dir(),
            grub_font: default_grub_font(),
            memtest_path: default_memtest_path_populate(),
        }
    }
}

/// Validation configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationConfig {
    /// Run QEMU UEFI boot test
    #[serde(default)]
    pub qemu_uefi_test: bool,

    /// Run QEMU Legacy BIOS boot test
    #[serde(default)]
    pub qemu_bios_test: bool,

    /// QEMU memory in MB
    #[serde(default = "default_qemu_memory_mb")]
    pub qemu_memory_mb: u64,

    /// QEMU timeout in seconds
    #[serde(default = "default_qemu_timeout")]
    pub qemu_timeout_secs: u64,
}

fn default_qemu_memory_mb() -> u64 {
    2048
}
fn default_qemu_timeout() -> u64 {
    300
}

impl Default for ValidationConfig {
    fn default() -> Self {
        Self {
            qemu_uefi_test: false,
            qemu_bios_test: false,
            qemu_memory_mb: default_qemu_memory_mb(),
            qemu_timeout_secs: default_qemu_timeout(),
        }
    }
}

/// Output configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputConfig {
    /// Generate SHA256 checksum
    #[serde(default = "default_true")]
    pub sha256: bool,

    /// Create xz compressed archive
    #[serde(default = "default_true")]
    pub xz_compress: bool,

    /// xz compression level (0-9)
    #[serde(default = "default_xz_level")]
    pub xz_level: u32,

    /// xz threads (0 = auto)
    #[serde(default = "default_xz_threads")]
    pub xz_threads: u32,

    /// Create GPG signature
    #[serde(default)]
    pub gpg_sign: bool,

    /// GPG key ID for signing
    #[serde(default)]
    pub gpg_key_id: Option<String>,
}

fn default_true() -> bool {
    true
}
fn default_xz_level() -> u32 {
    9
}
fn default_xz_threads() -> u32 {
    0
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            sha256: default_true(),
            xz_compress: default_true(),
            xz_level: default_xz_level(),
            xz_threads: default_xz_threads(),
            gpg_sign: false,
            gpg_key_id: None,
        }
    }
}

impl RecoveryUsbConfig {
    /// Load configuration from file.
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: RecoveryUsbConfig = toml::from_str(&content)?;
        Ok(config)
    }

    /// Load configuration from default locations.
    pub fn load_default() -> anyhow::Result<Self> {
        let paths = [
            "/etc/mark/recovery-usb.toml",
            "/usr/etc/mark/recovery-usb.toml",
            "./recovery-usb.toml",
        ];

        for path in paths {
            if std::path::Path::new(path).exists() {
                return Self::load(std::path::Path::new(path));
            }
        }

        Ok(Self::default())
    }

    /// Save configuration to file.
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}
