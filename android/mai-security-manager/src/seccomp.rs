//! Seccomp (Secure Computing) filter management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use libseccomp::{
    ScmpAction, ScmpArch, ScmpArgCompare, ScmpCompareOp, ScmpFilterContext, ScmpSyscall,
};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::io::FromRawFd;
use std::sync::Arc;
use std::sync::RwLock;
use tracing::{debug, info, warn};

/// AUDIT_ARCH_X86_64 token from `<linux/audit.h>` (x86_64 audit arch).
pub const AUDIT_ARCH_X86_64: i32 = 0xC000_003E_u32 as i32;
/// AUDIT_ARCH_I386 token from `<linux/audit.h>` (32-bit x86 audit arch).
pub const AUDIT_ARCH_I386: i32 = 0x4000_0003_u32 as i32;
/// AUDIT_ARCH_AARCH64 token from `<linux/audit.h>` (64-bit ARM audit arch).
pub const AUDIT_ARCH_AARCH64: i32 = 0xC000_00B7_u32 as i32;

/// Maximum Linux syscall argument index (syscalls take up to 6 arguments: 0..=5).
const MAX_SYSCALL_ARG_INDEX: u32 = 5;

/// Return the `<linux/audit.h>` architecture token for the native compilation target.
pub const fn native_audit_arch() -> i32 {
    #[cfg(target_arch = "x86_64")]
    {
        AUDIT_ARCH_X86_64
    }
    #[cfg(target_arch = "aarch64")]
    {
        AUDIT_ARCH_AARCH64
    }
    #[cfg(target_arch = "x86")]
    {
        AUDIT_ARCH_I386
    }
}

/// Return the default `<linux/audit.h>` architectures for built-in seccomp profiles.
///
/// On `x86_64`, includes [`AUDIT_ARCH_I386`] alongside [`AUDIT_ARCH_X86_64`] so
/// 32-bit x86 and ARM32 (`armeabi-v7a` / `armeabi` via `libndk_translation`)
/// syscalls are evaluated by the filter rather than killed on architecture mismatch.
pub fn default_audit_architectures() -> Vec<i32> {
    #[cfg(target_arch = "x86_64")]
    {
        vec![AUDIT_ARCH_X86_64, AUDIT_ARCH_I386]
    }
    #[cfg(target_arch = "aarch64")]
    {
        vec![AUDIT_ARCH_AARCH64]
    }
    #[cfg(target_arch = "x86")]
    {
        vec![AUDIT_ARCH_I386]
    }
}

/// Privileged, host-escape, or kernel-manipulation syscalls that must NEVER
/// appear in any built-in allowlist profile (`minimal`, `default`, `strict`)
/// and are blocked by default in [`crate::SecurityConfig`].
pub const DANGEROUS_SYSCALLS: &[&str] = &[
    "mount",
    "umount2",
    "chroot",
    "pivot_root",
    "reboot",
    "init_module",
    "finit_module",
    "delete_module",
    "kexec_load",
    "kexec_file_load",
    "ptrace",
    "setuid",
    "setgid",
    "setreuid",
    "setregid",
    "setgroups",
    "setresuid",
    "setresgid",
    "setfsuid",
    "setfsgid",
    "setuid32",
    "setgid32",
    "setreuid32",
    "setregid32",
    "setgroups32",
    "setresuid32",
    "setresgid32",
    "fchown32",
    "lchown32",
    "chown32",
    "setfsuid32",
    "setfsgid32",
    "capset",
    "iopl",
    "ioperm",
    "swapon",
    "swapoff",
    "sethostname",
    "setdomainname",
    "bpf",
    "userfaultfd",
    "keyctl",
    "add_key",
    "request_key",
    "perf_event_open",
    "open_by_handle_at",
    "setns",
    "unshare",
    "acct",
    "quotactl",
    "settimeofday",
    "adjtimex",
    "clock_settime",
    "clock_adjtime",
    "syslog",
    "vhangup",
    "modify_ldt",
    "lookup_dcookie",
    "process_vm_readv",
    "process_vm_writev",
    "kcmp",
    "io_uring_setup",
    "io_uring_enter",
    "io_uring_register",
    "mknod",
    "mknodat",
    "personality",
];

/// Return `true` when `nr` is a non-negative kernel syscall number or a valid
/// `libseccomp` pseudo-syscall (`__PNR_*`) recognized on the native
/// architecture.
///
/// Reserved sentinel values (`-1..=-99`, such as `__NR_SCMP_ERROR` and
/// `__NR_SCMP_UNDEF`) and unknown negative integers (such as `-999`) return
/// `false`.
pub fn is_valid_seccomp_syscall(nr: i32) -> bool {
    if nr >= 0 {
        return true;
    }
    ScmpSyscall::from(nr).get_name().is_ok()
}

/// Resolve a Linux syscall name to its native-architecture syscall number via `libseccomp`.
pub fn resolve_syscall_name(name: &str) -> SecurityResult<i64> {
    let syscall = ScmpSyscall::from_name(name).map_err(|e| {
        SecurityError::SeccompFilterError(format!("Failed to resolve syscall name '{name}': {e}"))
    })?;
    let nr = i32::from(syscall);
    if !is_valid_seccomp_syscall(nr) {
        return Err(SecurityError::SeccompFilterError(format!(
            "Resolved syscall '{name}' yielded invalid syscall number {nr}"
        )));
    }
    Ok(i64::from(nr))
}

/// Resolve all [`DANGEROUS_SYSCALLS`] supported on the native architecture
/// (including valid `libseccomp` `__PNR_*` 32-bit compat pseudo-syscalls)
/// to their `libseccomp` syscall numbers.
pub fn default_blocked_syscall_numbers() -> Vec<i64> {
    let mut seen = HashSet::with_capacity(DANGEROUS_SYSCALLS.len());
    let mut numbers = Vec::with_capacity(DANGEROUS_SYSCALLS.len());
    for &name in DANGEROUS_SYSCALLS {
        if let Ok(sc) = ScmpSyscall::from_name(name) {
            let nr = i32::from(sc);
            if is_valid_seccomp_syscall(nr) && seen.insert(i64::from(nr)) {
                numbers.push(i64::from(nr));
            }
        }
    }
    numbers
}

/// Seccomp filter action
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeccompAction {
    /// Kill the process
    Kill,
    /// Kill the thread
    KillThread,
    /// Return errno
    Errno(i32),
    /// Trap (SIGSYS)
    Trap,
    /// Trace
    Trace,
    /// Allow
    Allow,
    /// Notify userspace
    Notify,
}

/// Seccomp filter rule
#[derive(Debug, Clone)]
pub struct SeccompRule {
    pub syscall: i64,
    pub action: SeccompAction,
    pub args: Vec<SeccompArg>,
}

/// Seccomp argument filter
#[derive(Debug, Clone)]
pub struct SeccompArg {
    pub index: u32,
    pub op: SeccompArgOp,
    pub value: u64,
    pub mask: u64,
}

/// Seccomp argument operation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeccompArgOp {
    Equal,
    NotEqual,
    MaskedEqual,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
}

/// Seccomp filter profile
#[derive(Debug, Clone)]
pub struct SeccompFilter {
    pub name: String,
    pub default_action: SeccompAction,
    pub rules: Vec<SeccompRule>,
    pub architectures: Vec<i32>, // Audit architecture constants (`AUDIT_ARCH_*`)
}

/// Predefined filter profiles
pub mod profiles {
    use super::*;

    /// Essential least-privilege syscalls required for minimal process lifecycle
    /// (basic I/O, memory management, signals, futex, clocks, and exit).
    pub const MINIMAL_ALLOWLIST: &[&str] = &[
        "read",
        "write",
        "close",
        "fstat",
        "fstat64",
        "newfstatat",
        "fstatat64",
        "statx",
        "lseek",
        "_llseek",
        "pread64",
        "pwrite64",
        "readv",
        "writev",
        "openat",
        "faccessat",
        "readlinkat",
        "pipe2",
        "mmap",
        "mmap2",
        "mprotect",
        "munmap",
        "brk",
        "madvise",
        "rt_sigaction",
        "sigreturn",
        "rt_sigprocmask",
        "rt_sigreturn",
        "futex",
        "sched_yield",
        "arch_prctl",
        "set_thread_area",
        "set_tid_address",
        "set_robust_list",
        "getpid",
        "gettid",
        "getuid",
        "getuid32",
        "geteuid",
        "geteuid32",
        "getgid",
        "getgid32",
        "getegid",
        "getegid32",
        "clock_gettime",
        "gettimeofday",
        "getrandom",
        "exit",
        "exit_group",
    ];

    /// Additional non-privileged syscalls for general sandboxed application
    /// compatibility in the `default` profile.
    pub const DEFAULT_EXTRA_ALLOWLIST: &[&str] = &[
        // Safe filesystem operations inside the sandbox namespace
        "open",
        "stat",
        "lstat",
        "access",
        "readlink",
        "fcntl",
        "fcntl64",
        "flock",
        "fsync",
        "fdatasync",
        "truncate",
        "truncate64",
        "ftruncate",
        "ftruncate64",
        "getdents64",
        "getcwd",
        "chdir",
        "fchdir",
        "mkdir",
        "mkdirat",
        "rmdir",
        "unlink",
        "unlinkat",
        "rename",
        "renameat",
        "renameat2",
        "symlink",
        "symlinkat",
        "link",
        "linkat",
        "umask",
        "statfs",
        "statfs64",
        "fstatfs",
        "fstatfs64",
        "utimensat",
        "fchmod",
        "fchmodat",
        "chmod",
        "fallocate",
        "fadvise64_64",
        "copy_file_range",
        "sendfile",
        "sendfile64",
        "splice",
        "dup",
        "dup2",
        "dup3",
        "pipe",
        // Event polling and timers
        "poll",
        "ppoll",
        "select",
        "pselect6",
        "epoll_create1",
        "epoll_ctl",
        "epoll_wait",
        "epoll_pwait",
        "eventfd2",
        "timerfd_create",
        "timerfd_settime",
        "timerfd_gettime",
        "nanosleep",
        "clock_nanosleep",
        "clock_getres",
        "times",
        "getrusage",
        // Non-privileged thread/process and memory operations
        "clone",
        "clone3",
        "vfork",
        "wait4",
        "waitpid",
        "waitid",
        "getppid",
        "getpgrp",
        "getpgid",
        "getsid",
        "getgroups",
        "getgroups32",
        "getresuid",
        "getresuid32",
        "getresgid",
        "getresgid32",
        "getrlimit",
        "ugetrlimit",
        "prlimit64",
        "uname",
        "sysinfo",
        "sched_getaffinity",
        "sched_getparam",
        "sched_getscheduler",
        "tgkill",
        "tkill",
        "sigaction",
        "sigaltstack",
        "rt_sigpending",
        "rt_sigsuspend",
        "rt_sigtimedwait",
        "memfd_create",
        "mremap",
        "msync",
        "mincore",
        "prctl",
        "rseq",
        "execve",
        // Standard socket networking and IPC
        "socket",
        "socketcall",
        "connect",
        "accept",
        "accept4",
        "sendto",
        "recvfrom",
        "sendmsg",
        "recvmsg",
        "sendmmsg",
        "recvmmsg",
        "shutdown",
        "bind",
        "listen",
        "getsockname",
        "getpeername",
        "socketpair",
        "setsockopt",
        "getsockopt",
        "ioctl",
    ];

    /// Syscalls blocked by [`android_container`] (return `EPERM`) while
    /// permitting Android userspace requirements (`userfaultfd`, `ptrace`,
    /// `process_vm_readv`, `process_vm_writev`, `kcmp`, `clone`, `clone3`,
    /// `unshare`, `rseq`, `membarrier`, `prctl`, `memfd_create`) and LXC
    /// container early-boot `mount`/`umount2` (`reject_force_umount` enforced)
    /// within the container's isolated PID/user namespaces, matching
    /// `android/security/marklinux-android.seccomp.conf`.
    pub const ANDROID_CONTAINER_BLOCKED_SYSCALLS: &[&str] = &[
        "init_module",
        "finit_module",
        "delete_module",
        "kexec_load",
        "kexec_file_load",
        "setns",
        "bpf",
        "iopl",
        "ioperm",
        "swapon",
        "swapoff",
        "open_by_handle_at",
        "reboot",
        "add_key",
        "request_key",
        "keyctl",
        "perf_event_open",
        "quotactl",
        "modify_ldt",
        "lookup_dcookie",
        "acct",
        "settimeofday",
        "adjtimex",
        "clock_settime",
        "clock_adjtime",
        "clock_settime64",
        "clock_adjtime64",
        "stime",
        "sethostname",
        "setdomainname",
        "pivot_root",
        "nfsservctl",
        "tuxcall",
        "security",
        "afs_syscall",
        "vhangup",
        "syslog",
        "io_uring_setup",
        "io_uring_enter",
        "io_uring_register",
    ];

    /// Resolve a slice of syscall names on the native architecture into
    /// deduplicated rules using `action`.
    fn named_syscall_rules(
        names: &[&str],
        action: SeccompAction,
        seen: &mut HashSet<i64>,
    ) -> Vec<SeccompRule> {
        let mut rules = Vec::with_capacity(names.len());
        for &name in names {
            match ScmpSyscall::from_name(name) {
                Ok(sc) => {
                    let nr_i32 = i32::from(sc);
                    let nr = i64::from(nr_i32);
                    if is_valid_seccomp_syscall(nr_i32) && seen.insert(nr) {
                        rules.push(SeccompRule {
                            syscall: nr,
                            action,
                            args: vec![],
                        });
                    }
                }
                Err(e) => {
                    warn!("Skipping syscall '{name}' unavailable on native arch: {e}");
                }
            }
        }
        rules
    }

    /// Resolve a slice of syscall names on the native architecture into
    /// deduplicated `Allow` rules, refusing any syscall listed in
    /// [`DANGEROUS_SYSCALLS`].
    fn allow_named_syscalls(names: &[&str], seen: &mut HashSet<i64>) -> Vec<SeccompRule> {
        let safe_names: Vec<&str> = names
            .iter()
            .copied()
            .filter(|&name| {
                debug_assert!(
                    !DANGEROUS_SYSCALLS.contains(&name),
                    "dangerous syscall '{name}' must never appear in a built-in allowlist"
                );
                if DANGEROUS_SYSCALLS.contains(&name) {
                    warn!("Refusing to add dangerous syscall '{name}' to seccomp allowlist");
                    false
                } else {
                    true
                }
            })
            .collect();
        named_syscall_rules(&safe_names, SeccompAction::Allow, seen)
    }

    /// Minimal profile - only allow essential syscalls
    pub fn minimal() -> SeccompFilter {
        let mut seen = HashSet::with_capacity(MINIMAL_ALLOWLIST.len());
        SeccompFilter {
            name: "minimal".to_string(),
            default_action: SeccompAction::Kill,
            rules: allow_named_syscalls(MINIMAL_ALLOWLIST, &mut seen),
            architectures: default_audit_architectures(),
        }
    }

    /// Default profile - balanced least-privilege allowlist for sandboxed apps
    pub fn default() -> SeccompFilter {
        let mut seen =
            HashSet::with_capacity(MINIMAL_ALLOWLIST.len() + DEFAULT_EXTRA_ALLOWLIST.len());
        let mut rules = allow_named_syscalls(MINIMAL_ALLOWLIST, &mut seen);
        rules.extend(allow_named_syscalls(DEFAULT_EXTRA_ALLOWLIST, &mut seen));
        SeccompFilter {
            name: "default".to_string(),
            default_action: SeccompAction::Kill,
            rules,
            architectures: default_audit_architectures(),
        }
    }

    /// Strict profile - minimal syscalls only
    pub fn strict() -> SeccompFilter {
        let mut filter = minimal();
        filter.name = "strict".to_string();
        filter
    }

    /// Android container profile - denylist for full Waydroid/LXC Android
    /// userspace (`x86_64` + `x86` compat for ARM32/ARM64 Native Bridge),
    /// blocking host-escape/kernel-admin syscalls with `EPERM` while allowing
    /// ART 13 CMC GC (`userfaultfd`), `debuggerd`/`tombstoned` (`ptrace`,
    /// `process_vm_readv`, `process_vm_writev`), Mesa Vulkan DMA-BUF (`kcmp`),
    /// and Zygote/ARM translator threads (`clone`, `clone3`, `unshare`, `rseq`,
    /// `membarrier`, `prctl`).
    pub fn android_container() -> SeccompFilter {
        let mut seen = HashSet::with_capacity(ANDROID_CONTAINER_BLOCKED_SYSCALLS.len());
        SeccompFilter {
            name: "android_container".to_string(),
            default_action: SeccompAction::Allow,
            rules: named_syscall_rules(
                ANDROID_CONTAINER_BLOCKED_SYSCALLS,
                SeccompAction::Errno(libc::EPERM),
                &mut seen,
            ),
            architectures: default_audit_architectures(),
        }
    }
}

/// Create an anonymous in-memory file (memfd) used as an fd sink for
/// `libseccomp`'s `export_bpf` / `export_pfc`, which write to a raw fd.
fn anonymous_memfd(name: &str) -> SecurityResult<std::fs::File> {
    // memfd_create expects a NUL-terminated name.
    let mut c_name = name.as_bytes().to_vec();
    c_name.push(0);
    // SAFETY: memfd_create returns a fresh fd owned by this thread; wrapping
    // it in File::from_raw_fd transfers ownership without aliasing.
    let fd =
        unsafe { libc::memfd_create(c_name.as_ptr() as *const libc::c_char, libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(SecurityError::SeccompFilterError(format!(
            "memfd_create failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    // SAFETY: fd is fresh, owned, and not aliased anywhere else.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

/// Seccomp manager
pub struct SeccompManager {
    filters: Arc<RwLock<HashMap<String, SeccompFilter>>>,
    active_filters: Arc<RwLock<HashMap<u32, String>>>, // pid -> filter name
}

impl SeccompManager {
    pub fn new() -> SecurityResult<Self> {
        // Check if seccomp is available
        let _ = unsafe { libc::prctl(libc::PR_GET_SECCOMP, 0, 0, 0, 0) };

        Ok(Self {
            filters: Arc::new(RwLock::new(HashMap::new())),
            active_filters: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub async fn initialize(&self) -> SecurityResult<()> {
        // Register default profiles
        self.register_filter(profiles::minimal()).await?;
        self.register_filter(profiles::default()).await?;
        self.register_filter(profiles::strict()).await?;
        self.register_filter(profiles::android_container()).await?;

        info!("Seccomp manager initialized with default profiles");
        Ok(())
    }

    /// Register a seccomp filter profile
    pub async fn register_filter(&self, filter: SeccompFilter) -> SecurityResult<()> {
        let mut filters = self.filters.write().unwrap();
        if filters.contains_key(&filter.name) {
            return Err(SecurityError::SeccompFilterError(format!(
                "Filter '{}' already exists",
                filter.name
            )));
        }
        filters.insert(filter.name.clone(), filter);
        Ok(())
    }

    /// Apply a filter to a process
    pub async fn apply_filter(&self, pid: u32, filter_name: &str) -> SecurityResult<()> {
        let current_pid = std::process::id();
        if pid != current_pid {
            return Err(SecurityError::SeccompFilterError(format!(
                "Cannot load a seccomp filter into PID {pid} from PID {current_pid}; \
                 the target process must load its own filter or consume an exported LXC profile"
            )));
        }
        let filter = {
            let filters = self.filters.read().unwrap();
            filters.get(filter_name).cloned().ok_or_else(|| {
                SecurityError::SeccompFilterError(format!("Filter '{}' not found", filter_name))
            })?
        };

        // libseccomp loads the filter into this process. Loading into a
        // different process is not supported; those callers must install the
        // exported profile through the runtime that owns the process.
        self.load_filter_current_process(&filter)?;

        // Track active filter
        self.active_filters
            .write()
            .unwrap()
            .insert(pid, filter_name.to_string());

        info!("Applied seccomp filter '{}' to PID {}", filter_name, pid);
        Ok(())
    }

    /// Remove filter from process
    pub async fn remove_filter_for_pid(&self, pid: u32) -> SecurityResult<()> {
        self.active_filters.write().unwrap().remove(&pid);
        // Note: Can't actually remove seccomp filter once applied, only add more restrictive ones
        warn!(
            "Seccomp filter removal requested for PID {} - filters cannot be removed, only made more restrictive",
            pid
        );
        Ok(())
    }

    /// Get active filter for a process
    pub fn get_active_filter(&self, pid: u32) -> Option<String> {
        self.active_filters.read().unwrap().get(&pid).cloned()
    }

    /// List all registered filters
    pub fn list_filters(&self) -> Vec<String> {
        self.filters.read().unwrap().keys().cloned().collect()
    }

    /// Convert our SeccompAction to libseccomp's ScmpAction.
    fn to_scmp_action(action: &SeccompAction) -> ScmpAction {
        match action {
            SeccompAction::Kill => ScmpAction::KillProcess,
            SeccompAction::KillThread => ScmpAction::KillThread,
            SeccompAction::Errno(n) => ScmpAction::Errno(*n),
            SeccompAction::Trap => ScmpAction::Trap,
            SeccompAction::Trace => ScmpAction::Trace(0),
            SeccompAction::Allow => ScmpAction::Allow,
            SeccompAction::Notify => ScmpAction::Notify,
        }
    }

    /// Convert our [`SeccompArg`] to libseccomp's [`ScmpArgCompare`], validating
    /// argument index bounds and masked-equality invariants.
    fn to_scmp_arg_compare(arg: &SeccompArg) -> SecurityResult<ScmpArgCompare> {
        if arg.index > MAX_SYSCALL_ARG_INDEX {
            return Err(SecurityError::SeccompFilterError(format!(
                "Seccomp argument index {} exceeds maximum syscall argument index {MAX_SYSCALL_ARG_INDEX}",
                arg.index
            )));
        }

        let op = match arg.op {
            SeccompArgOp::Equal => ScmpCompareOp::Equal,
            SeccompArgOp::NotEqual => ScmpCompareOp::NotEqual,
            SeccompArgOp::MaskedEqual => {
                if (arg.value & arg.mask) != arg.value {
                    return Err(SecurityError::SeccompFilterError(format!(
                        "Invalid MaskedEqual seccomp comparator on arg {}: value {:#x} has bits outside mask {:#x}",
                        arg.index, arg.value, arg.mask
                    )));
                }
                ScmpCompareOp::MaskedEqual(arg.mask)
            }
            SeccompArgOp::GreaterThan => ScmpCompareOp::Greater,
            SeccompArgOp::GreaterThanOrEqual => ScmpCompareOp::GreaterEqual,
            SeccompArgOp::LessThan => ScmpCompareOp::Less,
            SeccompArgOp::LessThanOrEqual => ScmpCompareOp::LessOrEqual,
        };

        Ok(ScmpArgCompare::new(arg.index, op, arg.value))
    }

    /// Build a libseccomp `ScmpFilterContext` from our `SeccompFilter` definition.
    fn build_scmp_filter(&self, filter: &SeccompFilter) -> SecurityResult<ScmpFilterContext> {
        let default_action = Self::to_scmp_action(&filter.default_action);
        let mut scmp = ScmpFilterContext::new_filter(default_action).map_err(|e| {
            SecurityError::SeccompFilterError(format!("Failed to create ScmpFilterContext: {e}"))
        })?;

        // Validate and add architectures (fail closed on unknown audit arch tokens)
        for &arch in &filter.architectures {
            let scmp_arch = match arch {
                AUDIT_ARCH_X86_64 => ScmpArch::X8664,
                AUDIT_ARCH_I386 => ScmpArch::X86,
                AUDIT_ARCH_AARCH64 => ScmpArch::Aarch64,
                unknown => {
                    return Err(SecurityError::SeccompFilterError(format!(
                        "Unsupported seccomp audit architecture token: {unknown:#x}"
                    )));
                }
            };
            scmp.add_arch(scmp_arch).map_err(|e| {
                SecurityError::SeccompFilterError(format!("Failed to add arch: {e}"))
            })?;
        }

        // Add rules (applying argument conditionals whenever `rule.args` is non-empty)
        for rule in &filter.rules {
            let action = Self::to_scmp_action(&rule.action);
            // `ScmpSyscall::from` takes an i32; allow non-negative syscall numbers
            // and valid libseccomp `__PNR_*` pseudo-syscalls while rejecting
            // out-of-range, reserved (`-1..=-99`), or unknown negative numbers.
            let nr = i32::try_from(rule.syscall).map_err(|_| {
                SecurityError::SeccompFilterError(format!(
                    "syscall number {} is out of i32 range",
                    rule.syscall
                ))
            })?;
            if !is_valid_seccomp_syscall(nr) {
                return Err(SecurityError::SeccompFilterError(format!(
                    "syscall number {nr} is not a valid kernel syscall or libseccomp pseudo-syscall"
                )));
            }
            let syscall = ScmpSyscall::from(nr);

            if rule.args.is_empty() {
                scmp.add_rule(action, syscall).map_err(|e| {
                    SecurityError::SeccompFilterError(format!(
                        "Failed to add rule for syscall {}: {e}",
                        rule.syscall
                    ))
                })?;
            } else {
                let mut seen_indices = HashSet::with_capacity(rule.args.len());
                let mut comparators = Vec::with_capacity(rule.args.len());
                for arg in &rule.args {
                    if !seen_indices.insert(arg.index) {
                        return Err(SecurityError::SeccompFilterError(format!(
                            "Duplicate seccomp argument index {} in rule for syscall {}",
                            arg.index, rule.syscall
                        )));
                    }
                    comparators.push(Self::to_scmp_arg_compare(arg)?);
                }
                scmp.add_rule_conditional(action, syscall, &comparators)
                    .map_err(|e| {
                        SecurityError::SeccompFilterError(format!(
                            "Failed to add conditional rule for syscall {}: {e}",
                            rule.syscall
                        ))
                    })?;
            }
        }

        Ok(scmp)
    }

    /// Build BPF program bytes from filter using libseccomp.
    ///
    /// libseccomp's `export_bpf` writes to a raw file descriptor, so we use
    /// an anonymous memfd as an in-memory sink and read the bytes back.
    pub fn build_bpf_program(&self, filter: &SeccompFilter) -> SecurityResult<Vec<u8>> {
        let scmp = self.build_scmp_filter(filter)?;
        let mut memfd = anonymous_memfd(&filter.name)?;
        scmp.export_bpf(&mut memfd)
            .map_err(|e| SecurityError::SeccompFilterError(format!("Failed to export BPF: {e}")))?;
        memfd
            .seek(SeekFrom::Start(0))
            .map_err(|e| SecurityError::SeccompFilterError(format!("Failed to seek memfd: {e}")))?;
        let mut buf = Vec::new();
        memfd.read_to_end(&mut buf).map_err(|e| {
            SecurityError::SeccompFilterError(format!("Failed to read BPF from memfd: {e}"))
        })?;
        debug!(
            "Built BPF program for filter '{}' ({} bytes, {} rules)",
            filter.name,
            buf.len(),
            filter.rules.len()
        );
        Ok(buf)
    }

    /// Export a human-readable Pseudo Filter Code (PFC) dump of a filter.
    pub fn export_pfc_string(&self, filter: &SeccompFilter) -> SecurityResult<String> {
        let scmp = self.build_scmp_filter(filter)?;
        let mut memfd = anonymous_memfd(&filter.name)?;
        scmp.export_pfc(&mut memfd)
            .map_err(|e| SecurityError::SeccompFilterError(format!("Failed to export PFC: {e}")))?;
        memfd
            .seek(SeekFrom::Start(0))
            .map_err(|e| SecurityError::SeccompFilterError(format!("Failed to seek memfd: {e}")))?;
        let mut pfc = String::new();
        memfd.read_to_string(&mut pfc).map_err(|e| {
            SecurityError::SeccompFilterError(format!("Failed to read PFC from memfd: {e}"))
        })?;
        Ok(pfc)
    }

    /// Load a seccomp filter directly into the current process.
    ///
    /// This is irreversible: once loaded, the filter cannot be removed,
    /// only made more restrictive with additional filters.
    pub fn load_filter_current_process(&self, filter: &SeccompFilter) -> SecurityResult<()> {
        let scmp = self.build_scmp_filter(filter)?;
        scmp.load().map_err(|e| {
            SecurityError::SeccompFilterError(format!(
                "Failed to load seccomp filter '{}': {e}",
                filter.name
            ))
        })?;
        info!(
            "Loaded seccomp filter '{}' into current process (irreversible)",
            filter.name
        );
        Ok(())
    }

    /// Export a seccomp filter as a BPF binary file suitable for LXC's
    /// `lxc.seccomp.profile` configuration directive.
    pub fn export_bpf_file(
        &self,
        filter: &SeccompFilter,
        path: &std::path::Path,
    ) -> SecurityResult<()> {
        let scmp = self.build_scmp_filter(filter)?;
        let mut file = std::fs::File::create(path).map_err(|e| {
            SecurityError::SeccompFilterError(format!(
                "Failed to create file {}: {e}",
                path.display()
            ))
        })?;
        scmp.export_bpf(&mut file).map_err(|e| {
            SecurityError::SeccompFilterError(format!("Failed to export BPF to file: {e}"))
        })?;
        info!(
            "Exported seccomp filter '{}' to {} ({} rules)",
            filter.name,
            path.display(),
            filter.rules.len()
        );
        Ok(())
    }

    /// Get filter by name
    pub fn get_filter(&self, name: &str) -> Option<SeccompFilter> {
        self.filters.read().unwrap().get(name).cloned()
    }

    /// Get filter for an app
    pub async fn get_filter_for_app(&self, app_id: &str) -> SecurityResult<Option<SeccompFilter>> {
        // Look up the filter scoped to this app. An unknown app ID has
        // no filter (fail closed) instead of inheriting the default
        // filter.
        let filters = self.filters.read().unwrap();
        Ok(filters.get(app_id).cloned())
    }

    /// Remove a filter (only if not in use)
    pub async fn remove_filter(&self, name: &str) -> SecurityResult<()> {
        let mut filters = self.filters.write().unwrap();
        if !filters.contains_key(name) {
            return Err(SecurityError::SeccompFilterError(format!(
                "Filter '{}' not found",
                name
            )));
        }

        // Check if filter is in use before mutating the registered filter map.
        let in_use = self
            .active_filters
            .read()
            .unwrap()
            .values()
            .any(|n| n == name);
        if in_use {
            return Err(SecurityError::SeccompFilterError(format!(
                "Filter '{}' is in use",
                name
            )));
        }

        filters.remove(name);
        Ok(())
    }
}

impl Default for SeccompManager {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            filters: Arc::new(RwLock::new(HashMap::new())),
            active_filters: Arc::new(RwLock::new(HashMap::new())),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn initialize_registers_distinct_minimal_default_and_strict_profiles() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        manager
            .initialize()
            .await
            .expect("SeccompManager::initialize must register minimal, default, and strict");
        assert!(manager.get_filter("minimal").is_some());
        assert!(manager.get_filter("default").is_some());
        assert!(manager.get_filter("strict").is_some());
    }

    #[tokio::test]
    async fn remove_filter_preserves_filter_when_in_use() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        manager.initialize().await.expect("initialize");
        manager
            .active_filters
            .write()
            .unwrap()
            .insert(99999, "strict".to_string());

        let err = manager
            .remove_filter("strict")
            .await
            .expect_err("in-use filter must not be removed");
        assert!(err.to_string().contains("is in use"));
        assert!(
            manager.get_filter("strict").is_some(),
            "in-use filter must remain registered after failed removal"
        );
    }

    #[tokio::test]
    async fn apply_filter_rejects_external_pid_fail_closed() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        manager.initialize().await.expect("initialize");
        let other_pid = std::process::id().wrapping_add(1);
        let err = manager
            .apply_filter(other_pid, "minimal")
            .await
            .expect_err("loading seccomp into an external PID must fail closed");
        assert!(err.to_string().contains("Cannot load a seccomp filter"));
    }

    #[test]
    fn builtin_profiles_never_allow_dangerous_syscalls() {
        let required_denied = [
            "mount",
            "umount2",
            "chroot",
            "pivot_root",
            "reboot",
            "init_module",
            "finit_module",
            "delete_module",
            "kexec_load",
            "kexec_file_load",
            "ptrace",
            "setuid",
            "setgid",
            "setresuid",
            "setresgid",
            "capset",
            "iopl",
            "ioperm",
            "swapon",
            "swapoff",
            "sethostname",
            "setdomainname",
            "bpf",
            "userfaultfd",
            "keyctl",
            "add_key",
            "request_key",
            "perf_event_open",
            "open_by_handle_at",
        ];

        // Resolve both the required regression list and the full DANGEROUS_SYSCALLS list.
        let mut dangerous_numbers = HashMap::new();
        for &name in required_denied.iter().chain(DANGEROUS_SYSCALLS.iter()) {
            let nr = resolve_syscall_name(name)
                .unwrap_or_else(|e| panic!("dangerous syscall '{name}' must resolve: {e}"));
            dangerous_numbers.insert(nr, name);
        }

        let manager = SeccompManager::new().expect("SeccompManager::new");
        for filter in [profiles::minimal(), profiles::default(), profiles::strict()] {
            assert_eq!(
                filter.default_action,
                SeccompAction::Kill,
                "profile '{}' must fail closed with default Kill",
                filter.name
            );
            assert!(
                !filter.rules.is_empty(),
                "profile '{}' must define allowlist rules",
                filter.name
            );

            let mut seen = HashSet::new();
            for rule in &filter.rules {
                assert!(
                    seen.insert(rule.syscall),
                    "profile '{}' contains duplicate syscall rule {}",
                    filter.name,
                    rule.syscall
                );
                if rule.action == SeccompAction::Allow {
                    assert!(
                        !dangerous_numbers.contains_key(&rule.syscall),
                        "profile '{}' MUST NOT allow dangerous syscall '{}' (nr={})",
                        filter.name,
                        dangerous_numbers[&rule.syscall],
                        rule.syscall
                    );
                }
            }

            // Every built-in profile must compile to valid BPF bytecode.
            let bpf = manager
                .build_bpf_program(&filter)
                .unwrap_or_else(|e| panic!("profile '{}' BPF build failed: {e}", filter.name));
            assert!(
                !bpf.is_empty(),
                "profile '{}' must export non-empty BPF",
                filter.name
            );
        }
    }

    #[test]
    fn builtin_allowlist_names_all_resolve_on_native_arch() {
        for &name in profiles::MINIMAL_ALLOWLIST
            .iter()
            .chain(profiles::DEFAULT_EXTRA_ALLOWLIST.iter())
        {
            assert!(
                !DANGEROUS_SYSCALLS.contains(&name),
                "allowlist entry '{name}' overlaps DANGEROUS_SYSCALLS"
            );
            let nr = resolve_syscall_name(name)
                .unwrap_or_else(|e| panic!("allowlist syscall '{name}' failed to resolve: {e}"));
            let nr_i32 = i32::try_from(nr).expect("syscall number fits i32");
            assert!(
                is_valid_seccomp_syscall(nr_i32),
                "syscall '{name}' resolved to invalid nr {nr}"
            );
        }
    }

    #[test]
    fn is_valid_seccomp_syscall_accepts_valid_pnr_and_rejects_invalid_negatives() {
        assert!(is_valid_seccomp_syscall(0));
        #[cfg(target_arch = "x86_64")]
        {
            for name in [
                "mmap2",
                "fstat64",
                "fstatat64",
                "fcntl64",
                "_llseek",
                "getuid32",
                "sigreturn",
                "socketcall",
            ] {
                let nr = resolve_syscall_name(name).expect("resolve 32-bit compat syscall");
                assert!(
                    nr < -99,
                    "expected __PNR_* pseudo-syscall for {name}, got {nr}"
                );
                assert!(
                    is_valid_seccomp_syscall(nr as i32),
                    "valid __PNR_* pseudo-syscall '{name}' ({nr}) must be accepted"
                );
            }
        }
        for bad in [-1, -2, -99, -100, -999, i32::MIN] {
            assert!(
                !is_valid_seccomp_syscall(bad),
                "invalid negative syscall number {bad} must be rejected"
            );
        }
    }

    #[test]
    fn minimal_profile_includes_bionic_startup_32bit_syscalls() {
        let minimal = profiles::minimal();
        let minimal_nrs: HashSet<i64> = minimal.rules.iter().map(|r| r.syscall).collect();
        for name in [
            "mmap2",
            "fstat64",
            "fstatat64",
            "_llseek",
            "getuid32",
            "geteuid32",
            "getgid32",
            "getegid32",
            "sigreturn",
            "set_thread_area",
        ] {
            let nr = resolve_syscall_name(name).expect("resolve minimal 32-bit syscall");
            assert!(
                minimal_nrs.contains(&nr),
                "minimal profile must include 32-bit Bionic startup syscall '{name}' (nr={nr})"
            );
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn android13_32bit_bionic_compat_syscalls_resolve_and_emit_x86_pfc_rules() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        let default_filter = profiles::default();
        let default_nrs: HashSet<i64> = default_filter.rules.iter().map(|r| r.syscall).collect();

        let compat_syscalls = [
            "mmap2",
            "fstat64",
            "fstatat64",
            "_llseek",
            "getuid32",
            "geteuid32",
            "getgid32",
            "getegid32",
            "sigreturn",
            "set_thread_area",
            "fcntl64",
            "truncate64",
            "ftruncate64",
            "statfs64",
            "fstatfs64",
            "sendfile64",
            "getgroups32",
            "getresuid32",
            "getresgid32",
            "ugetrlimit",
            "socketcall",
            "sigaction",
            "waitpid",
            "vfork",
            "fadvise64_64",
        ];

        for name in compat_syscalls {
            let nr = resolve_syscall_name(name).expect("resolve compat syscall");
            assert!(
                default_nrs.contains(&nr),
                "default profile must include 32-bit Bionic compat syscall '{name}' (nr={nr})"
            );
        }

        let pfc = manager
            .export_pfc_string(&default_filter)
            .expect("export default PFC");
        let (_, x86_section) = pfc
            .split_once("filter for arch x86 (")
            .expect("PFC must contain an x86 arch section");

        for name in compat_syscalls {
            let expected_marker = format!("filter for syscall \"{name}\"");
            assert!(
                x86_section.contains(&expected_marker),
                "x86 compat PFC section must contain {expected_marker}; got:\n{x86_section}"
            );
        }
    }

    #[test]
    fn dangerous_32bit_privilege_and_ownership_syscalls_are_blocked() {
        let blocked = default_blocked_syscall_numbers();
        let dangerous_32bit = [
            "setuid32",
            "setgid32",
            "setreuid32",
            "setregid32",
            "setgroups32",
            "setresuid32",
            "setresgid32",
            "fchown32",
            "lchown32",
            "chown32",
            "setfsuid32",
            "setfsgid32",
        ];

        for name in dangerous_32bit {
            assert!(
                DANGEROUS_SYSCALLS.contains(&name),
                "DANGEROUS_SYSCALLS must include '{name}'"
            );
            assert!(
                !profiles::MINIMAL_ALLOWLIST.contains(&name)
                    && !profiles::DEFAULT_EXTRA_ALLOWLIST.contains(&name),
                "allowlist guard: dangerous syscall '{name}' must never be allowlisted"
            );
            let nr = resolve_syscall_name(name).expect("resolve dangerous 32-bit syscall");
            assert!(
                blocked.contains(&nr),
                "default_blocked_syscall_numbers() must include '{name}' (nr={nr})"
            );
        }

        for filter in [profiles::minimal(), profiles::default(), profiles::strict()] {
            let allowed: HashSet<i64> = filter.rules.iter().map(|r| r.syscall).collect();
            for name in dangerous_32bit {
                let nr = resolve_syscall_name(name).expect("resolve dangerous 32-bit syscall");
                assert!(
                    !allowed.contains(&nr),
                    "profile '{}' must not allow dangerous 32-bit syscall '{name}' (nr={nr})",
                    filter.name
                );
            }
        }
    }

    #[test]
    fn build_scmp_filter_accepts_valid_pnr_and_rejects_invalid_syscall_numbers() {
        let manager = SeccompManager::new().expect("SeccompManager::new");

        #[cfg(target_arch = "x86_64")]
        {
            let mmap2_nr = resolve_syscall_name("mmap2").expect("resolve mmap2");
            assert_eq!(mmap2_nr, -10029);
            let valid_pnr = SeccompFilter {
                name: "valid-pnr-custom".to_string(),
                default_action: SeccompAction::Kill,
                rules: vec![SeccompRule {
                    syscall: mmap2_nr,
                    action: SeccompAction::Allow,
                    args: vec![],
                }],
                architectures: default_audit_architectures(),
            };
            let pfc = manager
                .export_pfc_string(&valid_pnr)
                .expect("custom __PNR_mmap2 filter must build");
            assert!(
                pfc.contains("filter for syscall \"mmap2\" (192)"),
                "x86 section must resolve __PNR_mmap2 to x86 syscall 192:\n{pfc}"
            );
        }

        for bad_nr in [
            -1_i64,
            -2,
            -99,
            -999,
            i64::from(i32::MIN),
            i64::MAX,
            i64::MIN,
        ] {
            let bad_filter = SeccompFilter {
                name: format!("bad-syscall-{bad_nr}"),
                default_action: SeccompAction::Kill,
                rules: vec![SeccompRule {
                    syscall: bad_nr,
                    action: SeccompAction::Allow,
                    args: vec![],
                }],
                architectures: default_audit_architectures(),
            };
            let err = manager
                .build_bpf_program(&bad_filter)
                .expect_err(&format!("invalid syscall {bad_nr} must be rejected"));
            assert!(
                matches!(err, SecurityError::SeccompFilterError(_)),
                "expected SeccompFilterError for {bad_nr}, got {err:?}"
            );
        }
    }

    #[test]
    fn architectures_contain_no_bogus_0x3e7_and_unknown_arch_is_rejected() {
        for filter in [profiles::minimal(), profiles::default(), profiles::strict()] {
            assert!(
                !filter.architectures.contains(&0x3e7_i32),
                "profile '{}' must never contain bogus arch 0x3e7",
                filter.name
            );
            assert_eq!(
                filter.architectures,
                default_audit_architectures(),
                "profile '{}' must target the valid native and compat audit architectures",
                filter.name
            );
        }

        let manager = SeccompManager::new().expect("SeccompManager::new");
        let bogus_filter = SeccompFilter {
            name: "bogus-arch".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![],
            architectures: vec![0x3e7_i32],
        };
        let err = manager
            .build_bpf_program(&bogus_filter)
            .expect_err("bogus architecture 0x3e7 must fail closed");
        assert!(
            err.to_string()
                .contains("Unsupported seccomp audit architecture"),
            "unexpected error: {err}"
        );
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn x86_64_profiles_include_i386_compat_arch_for_arm32_and_x86_syscalls() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        for filter in [profiles::minimal(), profiles::default(), profiles::strict()] {
            assert!(
                filter.architectures.contains(&AUDIT_ARCH_X86_64),
                "profile '{}' must include AUDIT_ARCH_X86_64",
                filter.name
            );
            assert!(
                filter.architectures.contains(&AUDIT_ARCH_I386),
                "profile '{}' must include AUDIT_ARCH_I386 for 32-bit x86/ARM32 translation",
                filter.name
            );
            let pfc = manager
                .export_pfc_string(&filter)
                .unwrap_or_else(|e| panic!("profile '{}' PFC export failed: {e}", filter.name));
            assert!(
                pfc.contains("x86_64") && pfc.contains("filter for arch x86 ("),
                "profile '{}' PFC must include both x86_64 and x86 compat blocks:\n{pfc}",
                filter.name
            );
        }
    }

    #[test]
    fn build_scmp_filter_applies_conditional_rule_args_and_rejects_invalid_args() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        let socket_nr = resolve_syscall_name("socket").expect("resolve socket");

        let unconditional = SeccompFilter {
            name: "socket-uncond".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![SeccompRule {
                syscall: socket_nr,
                action: SeccompAction::Allow,
                args: vec![],
            }],
            architectures: vec![native_audit_arch()],
        };

        // Allow socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, ...) via Equal + MaskedEqual.
        let conditional = SeccompFilter {
            name: "socket-cond".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![SeccompRule {
                syscall: socket_nr,
                action: SeccompAction::Allow,
                args: vec![
                    SeccompArg {
                        index: 0,
                        op: SeccompArgOp::Equal,
                        value: libc::AF_UNIX as u64,
                        mask: 0,
                    },
                    SeccompArg {
                        index: 1,
                        op: SeccompArgOp::MaskedEqual,
                        value: libc::SOCK_STREAM as u64,
                        mask: 0x0f,
                    },
                ],
            }],
            architectures: vec![native_audit_arch()],
        };

        let pfc_uncond = manager
            .export_pfc_string(&unconditional)
            .expect("export unconditional PFC");
        let pfc_cond = manager
            .export_pfc_string(&conditional)
            .expect("export conditional PFC");
        assert_ne!(
            pfc_uncond, pfc_cond,
            "conditional rule arguments must alter the generated seccomp filter"
        );
        assert!(
            pfc_cond.contains("$a0") && pfc_cond.contains("$a1"),
            "exported PFC must encode both argument comparators ($a0 and $a1), got:\n{pfc_cond}"
        );

        let bpf_uncond = manager
            .build_bpf_program(&unconditional)
            .expect("unconditional BPF");
        let bpf_cond = manager
            .build_bpf_program(&conditional)
            .expect("conditional BPF");
        assert_ne!(
            bpf_uncond, bpf_cond,
            "conditional rule BPF must differ from unconditional rule BPF"
        );

        // Out-of-range syscall argument index (> 5) must fail closed.
        let bad_index = SeccompFilter {
            name: "bad-arg-index".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![SeccompRule {
                syscall: socket_nr,
                action: SeccompAction::Allow,
                args: vec![SeccompArg {
                    index: 6,
                    op: SeccompArgOp::Equal,
                    value: 1,
                    mask: 0,
                }],
            }],
            architectures: vec![native_audit_arch()],
        };
        assert!(
            manager.build_bpf_program(&bad_index).is_err(),
            "arg index 6 must be rejected"
        );

        // Duplicate argument index in the same rule must fail closed.
        let dup_index = SeccompFilter {
            name: "dup-arg-index".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![SeccompRule {
                syscall: socket_nr,
                action: SeccompAction::Allow,
                args: vec![
                    SeccompArg {
                        index: 0,
                        op: SeccompArgOp::Equal,
                        value: 1,
                        mask: 0,
                    },
                    SeccompArg {
                        index: 0,
                        op: SeccompArgOp::NotEqual,
                        value: 2,
                        mask: 0,
                    },
                ],
            }],
            architectures: vec![native_audit_arch()],
        };
        assert!(
            manager.build_bpf_program(&dup_index).is_err(),
            "duplicate arg index must be rejected"
        );

        // MaskedEqual with value bits outside mask must fail closed.
        let bad_mask = SeccompFilter {
            name: "bad-mask".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![SeccompRule {
                syscall: socket_nr,
                action: SeccompAction::Allow,
                args: vec![SeccompArg {
                    index: 1,
                    op: SeccompArgOp::MaskedEqual,
                    value: 0xf0,
                    mask: 0x0f,
                }],
            }],
            architectures: vec![native_audit_arch()],
        };
        assert!(
            manager.build_bpf_program(&bad_mask).is_err(),
            "MaskedEqual with value bits outside mask must be rejected"
        );
    }

    #[test]
    fn android_container_profile_allows_required_android_syscalls_and_blocks_escapes() {
        let manager = SeccompManager::new().expect("SeccompManager::new");
        let filter = profiles::android_container();
        assert_eq!(filter.name, "android_container");
        assert_eq!(filter.default_action, SeccompAction::Allow);

        #[cfg(target_arch = "x86_64")]
        {
            assert!(filter.architectures.contains(&AUDIT_ARCH_X86_64));
            assert!(filter.architectures.contains(&AUDIT_ARCH_I386));
        }

        let blocked_rules: HashMap<i64, SeccompAction> =
            filter.rules.iter().map(|r| (r.syscall, r.action)).collect();

        // Required allowed syscalls for ART 13 CMC GC, debuggerd/tombstoned,
        // Mesa Vulkan DMA-BUF, Zygote, LXC container init mounts, and
        // ARM32/ARM64 Native Bridge translators.
        let required_allowed = [
            "mount",
            "umount2",
            "userfaultfd",
            "ptrace",
            "process_vm_readv",
            "process_vm_writev",
            "kcmp",
            "clone",
            "clone3",
            "unshare",
            "rseq",
            "membarrier",
            "prctl",
        ];
        for name in required_allowed {
            let nr = resolve_syscall_name(name)
                .unwrap_or_else(|e| panic!("required allowed syscall '{name}' must resolve: {e}"));
            assert!(
                !blocked_rules.contains_key(&nr),
                "android_container() must NOT block '{name}' (nr={nr})"
            );
        }

        // Required blocked syscalls for host/kernel isolation (including 32-bit
        // time64 and legacy clock syscalls).
        let required_blocked = [
            "init_module",
            "finit_module",
            "delete_module",
            "kexec_load",
            "kexec_file_load",
            "setns",
            "bpf",
            "iopl",
            "ioperm",
            "swapon",
            "swapoff",
            "open_by_handle_at",
            "reboot",
            "clock_settime",
            "clock_adjtime",
            "clock_settime64",
            "clock_adjtime64",
            "stime",
        ];
        for name in required_blocked {
            let nr = resolve_syscall_name(name)
                .unwrap_or_else(|e| panic!("required blocked syscall '{name}' must resolve: {e}"));
            assert_eq!(
                blocked_rules.get(&nr),
                Some(&SeccompAction::Errno(libc::EPERM)),
                "android_container() must block '{name}' (nr={nr}) with EPERM"
            );
        }

        // Must compile cleanly to BPF and emit both x86_64 and x86 PFC rules.
        let bpf = manager
            .build_bpf_program(&filter)
            .expect("android_container BPF build must succeed");
        assert!(!bpf.is_empty());

        #[cfg(target_arch = "x86_64")]
        {
            let pfc = manager
                .export_pfc_string(&filter)
                .expect("android_container PFC export must succeed");
            let (x86_64_section, x86_section) = pfc
                .split_once("filter for arch x86 (")
                .expect("PFC must contain x86_64 and x86 arch sections");
            assert!(x86_64_section.contains("x86_64"));
            for name in ["init_module", "setns", "bpf", "reboot"] {
                let marker = format!("filter for syscall \"{name}\"");
                assert!(
                    x86_64_section.contains(&marker) && x86_section.contains(&marker),
                    "android_container PFC must include deny rule for {name} on both x86_64 and x86:\n{pfc}"
                );
            }
            for name in ["clock_settime64", "clock_adjtime64", "stime"] {
                let marker = format!("filter for syscall \"{name}\"");
                assert!(
                    x86_section.contains(&marker),
                    "android_container x86 PFC section must block 32-bit clock syscall {name}:\n{x86_section}"
                );
            }
        }
    }
}
