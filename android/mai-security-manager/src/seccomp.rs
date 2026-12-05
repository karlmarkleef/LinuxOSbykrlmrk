//! Seccomp (Secure Computing) filter management for MAI Security Manager

use crate::{SecurityError, SecurityResult};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::RwLock;
use tracing::{debug, error, info, warn};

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
    pub architectures: Vec<i32>, // Aud architecture constants
}

/// Predefined filter profiles
pub mod profiles {
    use super::*;

    /// Minimal profile - only allow essential syscalls
    pub fn minimal() -> SeccompFilter {
        SeccompFilter {
            name: "minimal".to_string(),
            default_action: SeccompAction::Kill,
            rules: vec![
                // Basic syscalls needed for process lifecycle
                SeccompRule {
                    syscall: 0,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // read
                SeccompRule {
                    syscall: 1,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // write
                SeccompRule {
                    syscall: 2,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // open
                SeccompRule {
                    syscall: 3,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // close
                SeccompRule {
                    syscall: 9,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // mmap
                SeccompRule {
                    syscall: 10,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // mprotect
                SeccompRule {
                    syscall: 11,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // munmap
                SeccompRule {
                    syscall: 12,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // brk
                SeccompRule {
                    syscall: 13,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // rt_sigaction
                SeccompRule {
                    syscall: 14,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // rt_sigprocmask
                SeccompRule {
                    syscall: 15,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // rt_sigreturn
                SeccompRule {
                    syscall: 22,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // pipe
                SeccompRule {
                    syscall: 33,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // access
                SeccompRule {
                    syscall: 59,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // execve
                SeccompRule {
                    syscall: 60,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // exit
                SeccompRule {
                    syscall: 61,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // wait4
                SeccompRule {
                    syscall: 62,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // kill
                SeccompRule {
                    syscall: 89,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // readlink
                SeccompRule {
                    syscall: 97,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // unlink
                SeccompRule {
                    syscall: 158,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // arch_prctl
                SeccompRule {
                    syscall: 202,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // futex
                SeccompRule {
                    syscall: 231,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // exit_group
                SeccompRule {
                    syscall: 257,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // openat
                SeccompRule {
                    syscall: 262,
                    action: SeccompAction::Allow,
                    args: vec![],
                }, // newfstatat
            ],
            architectures: vec![0x3e7_i32, 0xc000003e_u32 as i32], // x86_64, x86
        }
    }

    /// Default profile - balanced security and compatibility
    pub fn default() -> SeccompFilter {
        let mut filter = minimal();
        filter.name = "default".to_string();

        // Add more syscalls for general compatibility
        filter.rules.extend(vec![
            SeccompRule {
                syscall: 4,
                action: SeccompAction::Allow,
                args: vec![],
            }, // write
            SeccompRule {
                syscall: 5,
                action: SeccompAction::Allow,
                args: vec![],
            }, // open
            SeccompRule {
                syscall: 8,
                action: SeccompAction::Allow,
                args: vec![],
            }, // lseek
            SeccompRule {
                syscall: 16,
                action: SeccompAction::Allow,
                args: vec![],
            }, // ioctl
            SeccompRule {
                syscall: 17,
                action: SeccompAction::Allow,
                args: vec![],
            }, // pread64
            SeccompRule {
                syscall: 18,
                action: SeccompAction::Allow,
                args: vec![],
            }, // pwrite64
            SeccompRule {
                syscall: 20,
                action: SeccompAction::Allow,
                args: vec![],
            }, // writev
            SeccompRule {
                syscall: 21,
                action: SeccompAction::Allow,
                args: vec![],
            }, // readv
            SeccompRule {
                syscall: 23,
                action: SeccompAction::Allow,
                args: vec![],
            }, // readv
            SeccompRule {
                syscall: 24,
                action: SeccompAction::Allow,
                args: vec![],
            }, // readv
            SeccompRule {
                syscall: 32,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup
            SeccompRule {
                syscall: 34,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpid
            SeccompRule {
                syscall: 35,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getuid
            SeccompRule {
                syscall: 36,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getgid
            SeccompRule {
                syscall: 37,
                action: SeccompAction::Allow,
                args: vec![],
            }, // geteuid
            SeccompRule {
                syscall: 38,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getegid
            SeccompRule {
                syscall: 39,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getppid
            SeccompRule {
                syscall: 40,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgrp
            SeccompRule {
                syscall: 41,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 42,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpid
            SeccompRule {
                syscall: 43,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getppid
            SeccompRule {
                syscall: 44,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgrp
            SeccompRule {
                syscall: 45,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 46,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 47,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 48,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 49,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 50,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 51,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 52,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 53,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 54,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 55,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 56,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 57,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 58,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpgid
            SeccompRule {
                syscall: 63,
                action: SeccompAction::Allow,
                args: vec![],
            }, // uname
            SeccompRule {
                syscall: 64,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getdents
            SeccompRule {
                syscall: 72,
                action: SeccompAction::Allow,
                args: vec![],
            }, // fcntl
            SeccompRule {
                syscall: 79,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getcwd
            SeccompRule {
                syscall: 83,
                action: SeccompAction::Allow,
                args: vec![],
            }, // mkdir
            SeccompRule {
                syscall: 85,
                action: SeccompAction::Allow,
                args: vec![],
            }, // chdir
            SeccompRule {
                syscall: 86,
                action: SeccompAction::Allow,
                args: vec![],
            }, // fchdir
            SeccompRule {
                syscall: 87,
                action: SeccompAction::Allow,
                args: vec![],
            }, // rename
            SeccompRule {
                syscall: 88,
                action: SeccompAction::Allow,
                args: vec![],
            }, // mkdir
            SeccompRule {
                syscall: 89,
                action: SeccompAction::Allow,
                args: vec![],
            }, // rmdir
            SeccompRule {
                syscall: 90,
                action: SeccompAction::Allow,
                args: vec![],
            }, // unlink
            SeccompRule {
                syscall: 91,
                action: SeccompAction::Allow,
                args: vec![],
            }, // chmod
            SeccompRule {
                syscall: 92,
                action: SeccompAction::Allow,
                args: vec![],
            }, // fchmod
            SeccompRule {
                syscall: 93,
                action: SeccompAction::Allow,
                args: vec![],
            }, // chown
            SeccompRule {
                syscall: 94,
                action: SeccompAction::Allow,
                args: vec![],
            }, // fchown
            SeccompRule {
                syscall: 95,
                action: SeccompAction::Allow,
                args: vec![],
            }, // lchown
            SeccompRule {
                syscall: 96,
                action: SeccompAction::Allow,
                args: vec![],
            }, // umask
            SeccompRule {
                syscall: 98,
                action: SeccompAction::Allow,
                args: vec![],
            }, // chroot
            SeccompRule {
                syscall: 102,
                action: SeccompAction::Allow,
                args: vec![],
            }, // socket
            SeccompRule {
                syscall: 103,
                action: SeccompAction::Allow,
                args: vec![],
            }, // connect
            SeccompRule {
                syscall: 104,
                action: SeccompAction::Allow,
                args: vec![],
            }, // accept
            SeccompRule {
                syscall: 105,
                action: SeccompAction::Allow,
                args: vec![],
            }, // sendto
            SeccompRule {
                syscall: 106,
                action: SeccompAction::Allow,
                args: vec![],
            }, // recvfrom
            SeccompRule {
                syscall: 107,
                action: SeccompAction::Allow,
                args: vec![],
            }, // sendmsg
            SeccompRule {
                syscall: 108,
                action: SeccompAction::Allow,
                args: vec![],
            }, // recvmsg
            SeccompRule {
                syscall: 109,
                action: SeccompAction::Allow,
                args: vec![],
            }, // shutdown
            SeccompRule {
                syscall: 110,
                action: SeccompAction::Allow,
                args: vec![],
            }, // bind
            SeccompRule {
                syscall: 111,
                action: SeccompAction::Allow,
                args: vec![],
            }, // listen
            SeccompRule {
                syscall: 112,
                action: SeccompAction::Allow,
                args: vec![],
            }, // accept
            SeccompRule {
                syscall: 113,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getsockname
            SeccompRule {
                syscall: 114,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getpeername
            SeccompRule {
                syscall: 115,
                action: SeccompAction::Allow,
                args: vec![],
            }, // socketpair
            SeccompRule {
                syscall: 116,
                action: SeccompAction::Allow,
                args: vec![],
            }, // setsockopt
            SeccompRule {
                syscall: 117,
                action: SeccompAction::Allow,
                args: vec![],
            }, // getsockopt
            SeccompRule {
                syscall: 118,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup2
            SeccompRule {
                syscall: 120,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup2
            SeccompRule {
                syscall: 121,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 122,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 123,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 124,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 125,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 126,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 127,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 128,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 129,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 130,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 131,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 132,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 133,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 134,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 135,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 136,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 137,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 138,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 139,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 140,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 141,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 142,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 143,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 144,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 145,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 146,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 147,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 148,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 149,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 150,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 151,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 152,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 153,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 154,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 155,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 156,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 157,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 158,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 159,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 160,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 161,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 162,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 163,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 164,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 165,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 166,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 167,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 168,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 169,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 170,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 171,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 172,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 173,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 174,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 175,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 176,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 177,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 178,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 179,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 180,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 181,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 182,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 183,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 184,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 185,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 186,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 187,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 188,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 189,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 190,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 191,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 192,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 193,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 194,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 195,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 196,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 197,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 198,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 199,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 200,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 201,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 202,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 203,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 204,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 205,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 206,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 207,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 208,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 209,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 210,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 211,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 212,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 213,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 214,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 215,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 216,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 217,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 218,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 219,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 220,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 221,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 222,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 223,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 224,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 225,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 226,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 227,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 228,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 229,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
            SeccompRule {
                syscall: 230,
                action: SeccompAction::Allow,
                args: vec![],
            }, // dup3
        ]);
        filter
    }

    /// Strict profile - minimal syscalls only
    pub fn strict() -> SeccompFilter {
        minimal()
    }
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
        let filter = {
            let filters = self.filters.read().unwrap();
            filters.get(filter_name).cloned().ok_or_else(|| {
                SecurityError::SeccompFilterError(format!("Filter '{}' not found", filter_name))
            })?
        };

        // Build BPF program from filter
        let prog = self.build_bpf_program(&filter)?;

        // Apply to process
        self.apply_bpf_to_process(pid, &prog)?;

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

    /// Build BPF program from filter (simplified - would use libseccomp in production)
    fn build_bpf_program(&self, filter: &SeccompFilter) -> SecurityResult<Vec<u8>> {
        // This is a simplified implementation
        // In production, use libseccomp to generate proper BPF bytecode
        warn!("Using simplified BPF program builder - production should use libseccomp");
        Ok(vec![])
    }

    /// Apply BPF program to process
    fn apply_bpf_to_process(&self, pid: u32, prog: &[u8]) -> SecurityResult<()> {
        // In production, use libseccomp or seccomp syscall directly
        // This is a placeholder
        warn!("Applying BPF program to PID {} (placeholder)", pid);
        Ok(())
    }

    /// Get filter by name
    pub fn get_filter(&self, name: &str) -> Option<SeccompFilter> {
        self.filters.read().unwrap().get(name).cloned()
    }

    /// Get filter for an app
    pub async fn get_filter_for_app(&self, app_id: &str) -> SecurityResult<Option<SeccompFilter>> {
        // In a real implementation, this would look up the filter for the app
        // For now, return the default filter
        let filters = self.filters.read().unwrap();
        Ok(filters.get("default").cloned())
    }

    /// Remove a filter (only if not in use)
    pub async fn remove_filter(&self, name: &str) -> SecurityResult<()> {
        let mut filters = self.filters.write().unwrap();
        if filters.remove(name).is_none() {
            return Err(SecurityError::SeccompFilterError(format!(
                "Filter '{}' not found",
                name
            )));
        }

        // Check if filter is in use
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
