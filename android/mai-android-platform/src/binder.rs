//! Binder capability detection and runtime preflight (M4.18.9F.2)
//!
//! Provides **non-privileged, non-transactional** detection of the Binder IPC
//! stack on the kernel the Android container will run on. Device probes create
//! transient kernel state but do not make persistent changes. It distinguishes
//! the support levels the F.2/F.3 audits require:
//!
//! 1. kernel support compiled (`CONFIG_ANDROID_BINDER_IPC`): the driver is
//!    present (`ModuleState::BuiltIn` / `LoadedModule`),
//! 2. BinderFS available: the `binder` filesystem type is registered in
//!    `/proc/filesystems` (a driver compiled without `CONFIG_ANDROID_BINDERFS`
//!    is reported separately as `KernelSupport::DriverWithoutBinderfs`),
//! 3. a BinderFS instance mounted,
//! 4. Binder devices created inside it,
//! 5. the devices accessible to the caller,
//! 6. actual Binder IPC verified (never claimed by this module; see
//!    `tools/leos-binder-smoke`).
//!
//! **Namespace scope:** every probe runs in the caller's mount, IPC and PID
//! namespaces. A host-side report describes the *host*; it does not prove that
//! a container has mounted BinderFS or can reach Binder devices. To inspect a
//! container, run the detector (or the `binder-preflight` example) inside that
//! container's namespaces.
//!
//! Nothing here mounts filesystems, creates device nodes, or changes
//! permissions. Opening a Binder device node with `O_RDWR | O_NONBLOCK`
//! creates only transient driver state, and issuing `BINDER_VERSION` performs
//! no transaction; a successful `BINDER_VERSION` is reported as **protocol
//! check passed**, which is explicitly *not* a claim that Binder IPC works end
//! to end. Full IPC verification requires an authorized run of the smoke test
//! (`tools/leos-binder-smoke/leos-binder-smoke.c`).
//!
//! All paths are resolved relative to a configurable root (default `/`) so
//! unit tests can point the detector at synthetic fixtures.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, warn};

/// Binder driver protocol version observed on Linux 6.6
/// (`BINDER_CURRENT_PROTOCOL_VERSION` for 64-bit contexts). The probe reports
/// whatever the kernel returns; this constant is only used by tests and by
/// callers that want to sanity-check the result.
pub const EXPECTED_PROTOCOL_VERSION_6_6: i32 = 8;

/// `BINDER_VERSION = _IOWR('b', 9, struct binder_version)` from
/// `<linux/android/binder.h>`. Encoding: dir = read|write (3) at bits 30-31,
/// size = 4 at bits 16-29, type = `'b'` (0x62) at bits 8-15, nr = 9 at bits
/// 0-7.
const BINDER_VERSION: libc::c_ulong = ioctl_cmd(3, 0x62, 9, 4);

/// Kernel ioctl command encoding (see `asm-generic/ioctl.h`):
///   nr at bits [0:7], type at bits [8:15], size at bits [16:29],
///   dir at bits [30:31].
const fn ioctl_cmd(dir: u32, ty: u32, nr: u32, size: u32) -> libc::c_ulong {
    ((dir as libc::c_ulong & 0x3) << 30)
        | ((size as libc::c_ulong & 0x3fff) << 16)
        | ((ty as libc::c_ulong & 0xff) << 8)
        | (nr as libc::c_ulong & 0xff)
}

/// Mirror of `struct binder_version` from `<linux/android/binder.h>`.
#[repr(C)]
struct BinderVersionAbi {
    protocol_version: libc::c_int,
}

/// Errors returned by preflight operations.
#[derive(Error, Debug)]
pub enum BinderError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Binder device node not found: {0}")]
    DeviceNotFound(String),

    #[error("Binder device not accessible: {0}")]
    Inaccessible(String),

    #[error("Binder protocol probe failed: {0}")]
    ProtocolProbeFailed(String),
}

/// How the kernel provides Binder support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KernelSupport {
    /// The `binder` filesystem type is registered in `/proc/filesystems`:
    /// the Binder driver and BinderFS are both available.
    Registered,
    /// The Binder driver is present (sysfs/module or legacy `/proc/misc`
    /// device) but the `binder` filesystem type is not registered — the
    /// kernel was built without `CONFIG_ANDROID_BINDERFS`. Legacy misc
    /// devices may exist, but the per-container BinderFS model cannot work.
    DriverWithoutBinderfs,
    /// No driver and no filesystem registration found; Binder cannot be used
    /// on this kernel at all.
    Missing,
}

/// How the binder driver is present in the running kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModuleState {
    /// `/sys/module/binder_linux` exists and no module line is in
    /// `/proc/modules`: built-in (`=y`).
    BuiltIn,
    /// A `binder_linux` line is present in `/proc/modules`: loaded module.
    LoadedModule,
    /// Neither sysfs entry nor module line: not present on this kernel.
    NotPresent,
    /// Evidence is contradictory or unreadable.
    Unknown,
}

/// One BinderFS mount found in `/proc/mounts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinderfsMount {
    /// Mount point, e.g. `/dev/binderfs`.
    pub mount_point: String,
    /// Source field from `/proc/mounts` (often the fs type name itself).
    pub source: String,
    /// Mount options.
    pub options: String,
}

/// A node discovered inside a BinderFS mount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinderNode {
    pub name: String,
    /// True for the `binder-control` allocation device.
    pub is_control: bool,
    /// True for pseudo-files such as `features` or `stats`.
    pub is_pseudo_file: bool,
    /// Major number reported by the node's `rdev` (dynamic per boot; never
    /// hardcode these).
    pub major: u32,
    /// Minor number reported by the node's `rdev`.
    pub minor: u32,
    /// Whether the caller could open the node read/write.
    pub accessible: Option<bool>,
}

/// Result of a `BINDER_VERSION` probe on one device node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolProbe {
    /// The ioctl succeeded and returned this protocol version. This is a
    /// driver-level check only; it does not prove IPC.
    Ok(i32),
    /// The node could not be opened.
    Inaccessible(String),
    /// The node opened but the ioctl failed.
    IoctlFailed(String),
    /// Probe was not attempted.
    NotAttempted,
}

/// Overall readiness verdict for the Binder stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinderReadiness {
    /// No kernel support at all (level 1 not met).
    Unavailable,
    /// The kernel has the Binder driver but no BinderFS support
    /// (`CONFIG_ANDROID_BINDERFS` not set). The per-container BinderFS model
    /// is impossible on this kernel; legacy misc devices are not a substitute.
    BinderfsUnavailable,
    /// Filesystem type registered but no BinderFS mounted (level 2 only).
    NotMounted,
    /// BinderFS mounted but `binder-control` is missing (level 3 only).
    MountedNoControl,
    /// BinderFS mounted with control device but no usable binder devices
    /// (levels 2-3 met, level 4 not met).
    MountedNoDevices,
    /// Devices exist but accessibility was not probed (probing disabled):
    /// level 4 met, level 5 unverified.
    DevicesNotProbed,
    /// Devices exist but none is accessible to the caller (level 4 met,
    /// level 5 not met).
    Inaccessible,
    /// Devices are accessible but the BINDER_VERSION probe failed or was
    /// not attempted; this is distinct from ProtocolVerified and prevents
    /// false-positive readiness claims when a device node opens but the
    /// driver does not respond correctly.
    AccessibleProtocolUnverified,
    /// Devices are accessible and the BINDER_VERSION probe succeeded, but
    /// real IPC has **not** been verified (level 5 met, level 6 not met).
    ProtocolVerified,
    /// Real IPC was verified by an external, authorized smoke test. This
    /// module never sets this value itself; callers set it after running
    /// `tools/leos-binder-smoke` under authorization.
    IpcVerified,
}

/// Full preflight report; JSON-serializable for logging and tooling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightReport {
    /// Kernel release read from `/proc/sys/kernel/osrelease`, when readable.
    /// Recorded so evidence states which kernel was actually probed.
    #[serde(default)]
    pub kernel_release: Option<String>,
    pub kernel_support: KernelSupport,
    pub module_state: ModuleState,
    pub mounts: Vec<BinderfsMount>,
    /// Nodes keyed by mount point.
    pub devices: BTreeMap<String, Vec<BinderNode>>,
    /// Protocol probe for the first accessible device of the first mount,
    /// if any.
    pub protocol_probe: ProtocolProbe,
    pub readiness: BinderReadiness,
    /// Human-readable findings, one per check performed.
    pub notes: Vec<String>,
}

/// Non-privileged Binder capability reporter; it makes no persistent system
/// configuration changes and submits no Binder transactions.
///
/// `root` prefixes every inspected path (`/proc/...`, `/sys/...`, `/dev/...`)
/// so tests can point the detector at a fixture tree.
pub struct BinderPreflight {
    root: PathBuf,
    /// Whether to open device nodes and run the `BINDER_VERSION` probe. Opening
    /// a node creates transient Binder driver state, but submits no transaction.
    /// Callers can disable probing for passive discovery.
    probe_devices: bool,
}

impl BinderPreflight {
    /// Detector rooted at `/` for the live system.
    pub fn new() -> Self {
        Self {
            root: PathBuf::from("/"),
            probe_devices: true,
        }
    }

    /// Detector rooted at `root` (fixture tree or alternate rootfs).
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            probe_devices: true,
        }
    }

    /// Disable open/ioctl probing (passive discovery only).
    pub fn with_probing(mut self, enabled: bool) -> Self {
        self.probe_devices = enabled;
        self
    }

    /// Run the full preflight and produce a report.
    pub fn run(&self) -> Result<PreflightReport, BinderError> {
        let mut notes = Vec::new();

        let kernel_release = self.kernel_release();
        let kernel_support = self.filesystem_registered();
        let module_state = self.module_state();
        let mounts = self.find_binderfs_mounts();

        notes.push(format!("kernel_support={kernel_support:?}"));
        notes.push(format!("module_state={module_state:?}"));
        notes.push(format!("binderfs_mounts={}", mounts.len()));

        if kernel_support == KernelSupport::Missing {
            notes.push(
                "binder filesystem type not registered in /proc/filesystems; \
                 kernel lacks CONFIG_ANDROID_BINDER_IPC/CONFIG_ANDROID_BINDERFS \
                 or the module is not loaded"
                    .to_string(),
            );
        }
        if kernel_support == KernelSupport::DriverWithoutBinderfs {
            notes.push(
                "binder driver present but the binder filesystem is not \
                 registered; CONFIG_ANDROID_BINDERFS is not enabled, so the \
                 per-container BinderFS model is unavailable"
                    .to_string(),
            );
        }

        let mut devices: BTreeMap<String, Vec<BinderNode>> = BTreeMap::new();
        for mount in &mounts {
            let mount_path = self.root.join(mount.mount_point.trim_start_matches('/'));
            let found = self.discover_devices(&mount_path)?;
            notes.push(format!(
                "mount {}: {} node(s) discovered",
                mount.mount_point,
                found.len()
            ));
            devices.insert(mount.mount_point.clone(), found);
        }

        // Probe exactly once: the verdict must be derived from the same probe
        // result that is reported, otherwise a transient ioctl failure could
        // report `ProtocolVerified` next to a failed `protocol_probe`.
        let protocol_probe = if self.probe_devices {
            self.probe_first_device(&mounts, &devices, &mut notes)
        } else {
            ProtocolProbe::NotAttempted
        };
        let readiness = self.verdict(kernel_support, &mounts, &devices, &protocol_probe);

        notes.push(format!("readiness={readiness:?}"));

        Ok(PreflightReport {
            kernel_release,
            kernel_support,
            module_state,
            mounts,
            devices,
            protocol_probe,
            readiness,
            notes,
        })
    }

    /// Kernel release from `/proc/sys/kernel/osrelease`, when readable.
    fn kernel_release(&self) -> Option<String> {
        std::fs::read_to_string(self.root.join("proc/sys/kernel/osrelease"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// Level 2: is the `binder` filesystem type registered?
    ///
    /// A driver without BinderFS is reported as
    /// [`KernelSupport::DriverWithoutBinderfs`] rather than being conflated
    /// with a kernel that has no Binder support at all.
    pub fn filesystem_registered(&self) -> KernelSupport {
        let path = self.root.join("proc/filesystems");
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                if parse_filesystems(&content).iter().any(|fs| fs == "binder") {
                    KernelSupport::Registered
                } else if self.binder_driver_present() {
                    KernelSupport::DriverWithoutBinderfs
                } else {
                    KernelSupport::Missing
                }
            }
            Err(e) => {
                warn!("cannot read {}: {e}", path.display());
                // The filesystem list is unreadable, but sysfs/module evidence
                // may still prove the driver exists.
                if self.binder_driver_present() {
                    KernelSupport::DriverWithoutBinderfs
                } else {
                    KernelSupport::Missing
                }
            }
        }
    }

    /// Whether the Binder driver is present even without BinderFS.
    ///
    /// `module_state` covers built-in and module builds. Legacy
    /// (`CONFIG_ANDROID_BINDERFS=n`) kernels additionally register misc
    /// devices, visible as `<minor> binder` in `/proc/misc`.
    fn binder_driver_present(&self) -> bool {
        if self.module_state() != ModuleState::NotPresent {
            return true;
        }
        std::fs::read_to_string(self.root.join("proc/misc"))
            .map(|content| {
                content
                    .lines()
                    .any(|line| line.split_whitespace().nth(1) == Some("binder"))
            })
            .unwrap_or(false)
    }

    /// Level 1 detail: how the driver is present in the running kernel.
    pub fn module_state(&self) -> ModuleState {
        let sysfs = self.root.join("sys/module/binder_linux");
        let sysfs_present = sysfs.exists();

        let modules_line = std::fs::read(self.root.join("proc/modules"))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .map(|c| {
                c.lines()
                    .any(|l| l.split_whitespace().next() == Some("binder_linux"))
            })
            .unwrap_or(false);

        match (sysfs_present, modules_line) {
            (true, true) => ModuleState::LoadedModule,
            (true, false) => ModuleState::BuiltIn,
            (false, true) => ModuleState::LoadedModule,
            (false, false) => ModuleState::NotPresent,
        }
    }

    /// Level 3: find every BinderFS mount in `/proc/mounts`.
    pub fn find_binderfs_mounts(&self) -> Vec<BinderfsMount> {
        let path = self.root.join("proc/mounts");
        match std::fs::read_to_string(&path) {
            Ok(content) => parse_mounts(&content),
            Err(e) => {
                warn!("cannot read {}: {e}", path.display());
                Vec::new()
            }
        }
    }

    /// Level 4: discover nodes inside one BinderFS mount point. Device
    /// numbers are read from the node metadata at runtime; they are dynamic
    /// per boot and must never be hardcoded.
    pub fn discover_devices(&self, mount_point: &Path) -> Result<Vec<BinderNode>, BinderError> {
        let mut nodes = Vec::new();
        let entries = match std::fs::read_dir(mount_point) {
            Ok(entries) => entries,
            Err(e) => {
                debug!("cannot list {}: {e}", mount_point.display());
                return Ok(nodes);
            }
        };

        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    warn!("bad directory entry in {}: {e}", mount_point.display());
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    warn!("cannot stat {name}: {e}");
                    continue;
                }
            };

            use std::os::unix::fs::{FileTypeExt, MetadataExt};
            let is_char = meta.file_type().is_char_device();
            let (major, minor) = if is_char {
                let rdev = meta.rdev() as u64;
                (decode_major(rdev), decode_minor(rdev))
            } else {
                (0, 0)
            };

            let is_control = name == "binder-control" && is_char;
            let is_pseudo_file = !is_char;

            let accessible = if is_char && self.probe_devices {
                Some(probe_open(&entry.path()))
            } else {
                None
            };

            nodes.push(BinderNode {
                name,
                is_control,
                is_pseudo_file,
                major,
                minor,
                accessible,
            });
        }

        nodes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(nodes)
    }

    /// Probe the first accessible binder device with `BINDER_VERSION`.
    fn probe_first_device(
        &self,
        mounts: &[BinderfsMount],
        devices: &BTreeMap<String, Vec<BinderNode>>,
        notes: &mut Vec<String>,
    ) -> ProtocolProbe {
        for mount in mounts {
            if let Some(nodes) = devices.get(&mount.mount_point) {
                for node in nodes {
                    if node.is_pseudo_file || node.is_control {
                        continue;
                    }
                    if node.accessible != Some(true) {
                        continue;
                    }
                    let path = self
                        .root
                        .join(mount.mount_point.trim_start_matches('/'))
                        .join(&node.name);
                    let probe = probe_binder_version(&path);
                    notes.push(format!("protocol probe {}: {probe:?}", path.display()));
                    return probe;
                }
            }
        }
        ProtocolProbe::NotAttempted
    }

    /// Combine the structural findings into a readiness verdict. Protocol
    /// probe results never upgrade a verdict to `IpcVerified`, and the verdict
    /// is derived from the same probe result reported in `protocol_probe`.
    fn verdict(
        &self,
        support: KernelSupport,
        mounts: &[BinderfsMount],
        devices: &BTreeMap<String, Vec<BinderNode>>,
        protocol_probe: &ProtocolProbe,
    ) -> BinderReadiness {
        if support == KernelSupport::Missing {
            return BinderReadiness::Unavailable;
        }
        if support == KernelSupport::DriverWithoutBinderfs {
            return BinderReadiness::BinderfsUnavailable;
        }
        if mounts.is_empty() {
            return BinderReadiness::NotMounted;
        }

        let has_control = devices.values().flatten().any(|n| n.is_control);
        if !has_control {
            return BinderReadiness::MountedNoControl;
        }

        let binder_devices: Vec<&BinderNode> = devices
            .values()
            .flatten()
            .filter(|n| !n.is_control && !n.is_pseudo_file)
            .collect();
        if binder_devices.is_empty() {
            return BinderReadiness::MountedNoDevices;
        }

        // Accessibility was only probed for char devices. A device with
        // `accessible == None` was not probed (probing disabled), so it is
        // unverified rather than known-inaccessible.
        if !self.probe_devices {
            // Devices exist but accessibility was not probed.
            return BinderReadiness::DevicesNotProbed;
        }

        let any_accessible = binder_devices.iter().any(|n| n.accessible == Some(true));
        if !any_accessible {
            return BinderReadiness::Inaccessible;
        }

        // Accessibility alone does not prove the Binder driver responds to
        // BINDER_VERSION. Only upgrade to ProtocolVerified when the reported
        // probe succeeded; otherwise report the distinct
        // AccessibleProtocolUnverified state so callers never mistake an
        // openable device node for a working Binder IPC stack.
        match protocol_probe {
            ProtocolProbe::Ok(_) => BinderReadiness::ProtocolVerified,
            _ => BinderReadiness::AccessibleProtocolUnverified,
        }
    }
}

impl Default for BinderPreflight {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse `/proc/filesystems` content into filesystem type names. Lines look
/// like `nodev\tbinder` or `\text4`.
fn parse_filesystems(content: &str) -> Vec<String> {
    content
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            fields.last().map(|name| name.to_string())
        })
        .collect()
}

/// Parse `/proc/mounts` content and keep only `binder` mounts.
fn parse_mounts(content: &str) -> Vec<BinderfsMount> {
    content
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() >= 4 && fields[2] == "binder" {
                Some(BinderfsMount {
                    source: fields[0].to_string(),
                    mount_point: fields[1].to_string(),
                    options: fields[3].to_string(),
                })
            } else {
                None
            }
        })
        .collect()
}

/// Kernel `MAJOR()` decoding from a `dev_t` value.
fn decode_major(rdev: u64) -> u32 {
    (((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff)) as u32
}

/// Kernel `MINOR()` decoding from a `dev_t` value.
fn decode_minor(rdev: u64) -> u32 {
    ((rdev & 0xff) | ((rdev >> 12) & !0xff)) as u32
}

/// Side-effect-free accessibility probe: open the node and close it.
fn probe_open(path: &Path) -> bool {
    use std::os::fd::FromRawFd;
    let c_path = match std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) {
        Ok(p) => p,
        Err(_) => return false,
    };
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return false;
    }
    // SAFETY: `open` succeeded and returned an fd we own; File closes it.
    let _file = unsafe { std::fs::File::from_raw_fd(fd) };
    true
}

/// Non-transactional diagnostic probe: open the node, issue `BINDER_VERSION`,
/// and read the protocol version. Opening the node creates transient Binder
/// driver state, but this probe makes no persistent configuration change and
/// submits no Binder transaction. Passing it is **not** evidence that Binder
/// IPC works; it only proves the driver answers on this node.
fn probe_binder_version(path: &Path) -> ProtocolProbe {
    use std::os::fd::FromRawFd;

    let c_path = match std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) {
        Ok(p) => p,
        Err(e) => return ProtocolProbe::IoctlFailed(format!("bad path: {e}")),
    };

    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return ProtocolProbe::Inaccessible(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: `open` succeeded and returned an fd we own; File closes it.
    let _file = unsafe { std::fs::File::from_raw_fd(fd) };

    let mut version = BinderVersionAbi {
        protocol_version: 0,
    };
    let ret = unsafe { libc::ioctl(fd, BINDER_VERSION, &mut version as *mut BinderVersionAbi) };
    if ret < 0 {
        return ProtocolProbe::IoctlFailed(std::io::Error::last_os_error().to_string());
    }
    ProtocolProbe::Ok(version.protocol_version)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binder_version_ioctl_encoding_matches_uapi() {
        // _IOWR('b', 9, struct binder_version): dir=3, size=4, type=0x62, nr=9
        assert_eq!(BINDER_VERSION, 0xC004_6209);
    }

    #[test]
    fn parses_proc_filesystems() {
        let content = "nodev\tsysfs\nnodev\tbinder\n\text4\nnodev\ttmpfs\n";
        let fs = parse_filesystems(content);
        assert_eq!(fs, vec!["sysfs", "binder", "ext4", "tmpfs"]);
    }

    #[test]
    fn parses_mounts_and_filters_binder() {
        let content = "/dev/sda1 / ext4 rw 0 0\nbinder /dev/binderfs binder rw,relatime 0 0\n\
                       tmpfs /run tmpfs rw 0 0\n";
        let mounts = parse_mounts(content);
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].mount_point, "/dev/binderfs");
        assert_eq!(mounts[0].source, "binder");
        assert_eq!(mounts[0].options, "rw,relatime");
    }

    #[test]
    fn decodes_dev_t_major_minor() {
        // makedev(10, 223) style encoding as used by the kernel.
        let rdev: u64 = ((10u64 & 0xfff) << 8) | (223 & 0xff);
        assert_eq!(decode_major(rdev), 10);
        assert_eq!(decode_minor(rdev), 223);
        // Minor > 255 uses the high minor bits (binderfs allocates minors
        // dynamically at boot, so large values are realistic).
        let rdev2: u64 = ((248u64 & 0xfff) << 8) | (259 & 0xff) | ((259 & !0xff) << 12);
        assert_eq!(decode_major(rdev2), 248);
        assert_eq!(decode_minor(rdev2), 259);
    }

    #[test]
    fn missing_filesystems_reports_unavailable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        assert_eq!(report.kernel_support, KernelSupport::Missing);
        assert_eq!(report.readiness, BinderReadiness::Unavailable);
    }

    #[test]
    fn registered_but_unmounted_reports_not_mounted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let proc = dir.path().join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        std::fs::write(proc.join("filesystems"), "nodev\tbinder\n").unwrap();
        std::fs::write(proc.join("mounts"), "/dev/sda1 / ext4 rw 0 0\n").unwrap();

        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        assert_eq!(report.kernel_support, KernelSupport::Registered);
        assert_eq!(report.readiness, BinderReadiness::NotMounted);
    }

    #[test]
    fn mounted_with_control_but_no_devices_reports_mounted_no_devices() {
        let dir = tempfile::tempdir().expect("tempdir");
        let proc = dir.path().join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        std::fs::write(proc.join("filesystems"), "nodev\tbinder\n").unwrap();
        std::fs::write(proc.join("mounts"), "binder /bfs binder rw,relatime 0 0\n").unwrap();

        // Fixture mount with only pseudo entries (regular files stand in for
        // `features`; char devices cannot be created without privilege).
        let bfs = dir.path().join("bfs");
        std::fs::create_dir_all(&bfs).unwrap();
        std::fs::write(bfs.join("features"), "oneway\n").unwrap();

        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        // No binder-control node in the fixture: level 3 met, control absent.
        assert_eq!(report.readiness, BinderReadiness::MountedNoControl);
    }

    #[test]
    fn module_state_not_present_without_sysfs_or_modules() {
        let dir = tempfile::tempdir().expect("tempdir");
        let preflight = BinderPreflight::with_root(dir.path());
        assert_eq!(preflight.module_state(), ModuleState::NotPresent);
    }

    #[test]
    fn module_state_builtin_when_sysfs_present_and_no_module_line() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sysmod = dir.path().join("sys/module/binder_linux");
        std::fs::create_dir_all(&sysmod).unwrap();
        let proc = dir.path().join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        std::fs::write(
            proc.join("modules"),
            "overlay 204800 0 - Live 0xffffffff00000000\n",
        )
        .unwrap();

        let preflight = BinderPreflight::with_root(dir.path());
        assert_eq!(preflight.module_state(), ModuleState::BuiltIn);
    }

    #[test]
    fn module_state_loaded_when_modules_line_present() {
        let dir = tempfile::tempdir().expect("tempdir");
        let proc = dir.path().join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        std::fs::write(
            proc.join("modules"),
            "binder_linux 204800 0 - Live 0xffffffff00000000\n",
        )
        .unwrap();

        let preflight = BinderPreflight::with_root(dir.path());
        assert_eq!(preflight.module_state(), ModuleState::LoadedModule);
    }

    #[test]
    fn report_is_json_serializable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        let json = serde_json::to_string(&report).expect("serialize");
        assert!(json.contains("readiness"));
    }

    #[test]
    fn driver_without_binderfs_is_distinguished_from_missing_driver() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sysmod = dir.path().join("sys/module/binder_linux");
        std::fs::create_dir_all(&sysmod).unwrap();
        let proc = dir.path().join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        // Driver built in, but CONFIG_ANDROID_BINDERFS is off: no `binder`
        // filesystem type registration.
        std::fs::write(proc.join("filesystems"), "nodev\tsysfs\n\text4\n").unwrap();
        std::fs::write(proc.join("mounts"), "/dev/sda1 / ext4 rw 0 0\n").unwrap();

        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        assert_eq!(report.kernel_support, KernelSupport::DriverWithoutBinderfs);
        assert_eq!(report.readiness, BinderReadiness::BinderfsUnavailable);
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.contains("CONFIG_ANDROID_BINDERFS")),
            "report must explain the missing BinderFS support"
        );
    }

    #[test]
    fn legacy_misc_driver_is_detected_without_sysfs() {
        let dir = tempfile::tempdir().expect("tempdir");
        let proc = dir.path().join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        std::fs::write(proc.join("filesystems"), "nodev\tsysfs\n").unwrap();
        std::fs::write(proc.join("mounts"), "").unwrap();
        // Legacy mode registers misc devices named after the configured list.
        std::fs::write(proc.join("misc"), "56 binder\n57 hwbinder\n").unwrap();

        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        assert_eq!(report.kernel_support, KernelSupport::DriverWithoutBinderfs);
        assert_eq!(report.readiness, BinderReadiness::BinderfsUnavailable);
    }

    fn synthetic_ready_mount() -> (Vec<BinderfsMount>, BTreeMap<String, Vec<BinderNode>>) {
        let mount = BinderfsMount {
            mount_point: "/dev/binderfs".to_string(),
            source: "binder".to_string(),
            options: "rw,relatime".to_string(),
        };
        let nodes = vec![
            BinderNode {
                name: "binder-control".to_string(),
                is_control: true,
                is_pseudo_file: false,
                major: 248,
                minor: 0,
                accessible: Some(false),
            },
            BinderNode {
                name: "binder".to_string(),
                is_control: false,
                is_pseudo_file: false,
                major: 248,
                minor: 1,
                accessible: Some(true),
            },
        ];
        let mut devices = BTreeMap::new();
        devices.insert("/dev/binderfs".to_string(), nodes);
        (vec![mount], devices)
    }

    #[test]
    fn verdict_uses_the_reported_protocol_probe_result() {
        let (mounts, devices) = synthetic_ready_mount();
        let preflight = BinderPreflight::new();
        let verified = preflight.verdict(
            KernelSupport::Registered,
            &mounts,
            &devices,
            &ProtocolProbe::Ok(8),
        );
        assert_eq!(verified, BinderReadiness::ProtocolVerified);

        // Same structure, failed probe: readiness must not be upgraded.
        let unverified = preflight.verdict(
            KernelSupport::Registered,
            &mounts,
            &devices,
            &ProtocolProbe::IoctlFailed("EINVAL".to_string()),
        );
        assert_eq!(unverified, BinderReadiness::AccessibleProtocolUnverified);
    }

    #[test]
    fn kernel_release_is_reported_when_available() {
        let dir = tempfile::tempdir().expect("tempdir");
        let kern = dir.path().join("proc/sys/kernel");
        std::fs::create_dir_all(&kern).unwrap();
        std::fs::write(kern.join("osrelease"), "6.6.164-leos-m4.18.9e\n").unwrap();
        let proc = dir.path().join("proc");
        std::fs::write(proc.join("filesystems"), "nodev\tsysfs\n").unwrap();

        let preflight = BinderPreflight::with_root(dir.path()).with_probing(false);
        let report = preflight.run().expect("preflight runs");
        assert_eq!(
            report.kernel_release.as_deref(),
            Some("6.6.164-leos-m4.18.9e")
        );
        assert_eq!(report.kernel_support, KernelSupport::Missing);
    }
}
