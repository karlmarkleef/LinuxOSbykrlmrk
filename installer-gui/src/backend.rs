//! Real installation process backend.
//!
//! The graphical front end never partitions or formats anything itself. It
//! writes a one-time ERASE token, starts the real Python engine through the
//! existing polkit wrapper, streams its output, and reports the result.

use crate::config::{InstallRequest, parse_progress_line};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// Progress or completion event from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallEvent {
    /// A parsed `NN% message` line.
    Progress { percent: u8, message: String },
    /// An informational or error line.
    Log(String),
    /// The engine exited.
    Finished { success: bool, detail: String },
}

/// Confirm token content expected by the engine.
pub const CONFIRM_TOKEN: &str = "ERASE";

/// A process backend for the real engine.
pub struct InstallerBackend {
    program: PathBuf,
    prefix: Vec<PathBuf>,
    script: PathBuf,
}

fn first_executable(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn effective_uid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

impl InstallerBackend {
    /// Discover the real engine and the correct privilege path.
    pub fn system() -> Result<Self, String> {
        let script = std::env::var_os("MARK_INSTALLER_SCRIPT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/share/marklinux/installer/install.py"));
        let python = first_executable(&["/usr/bin/python3", "/usr/bin/python"])
            .unwrap_or_else(|| PathBuf::from("python3"));
        let wrapper = PathBuf::from("/usr/local/bin/mark-install");
        let pkexec = PathBuf::from("/usr/bin/pkexec");
        if effective_uid() == 0 {
            return Ok(Self {
                program: python,
                prefix: Vec::new(),
                script,
            });
        }
        if wrapper.is_file() && pkexec.is_file() {
            return Ok(Self {
                program: pkexec,
                prefix: vec![wrapper],
                script,
            });
        }
        if script.is_file() {
            return Ok(Self {
                program: python,
                prefix: Vec::new(),
                script,
            });
        }
        Err("The Mark Linux installer engine was not found in this image.".to_owned())
    }

    /// Build the complete process command. Kept separate so tests can inspect
    /// the argument list without starting anything.
    pub fn command(&self, request: &InstallRequest, confirm_file: &Path) -> (PathBuf, Vec<String>) {
        let mut arguments: Vec<String> = self
            .prefix
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        if self.prefix.is_empty() {
            arguments.push(self.script.display().to_string());
        }
        arguments.extend(request.engine_arguments(confirm_file));
        (self.program.clone(), arguments)
    }

    /// Spawn the engine and stream its output to the caller.
    pub fn start(
        &self,
        request: &InstallRequest,
        confirm_file: &Path,
    ) -> Result<Receiver<InstallEvent>, String> {
        request.validate()?;
        let (program, arguments) = self.command(request, confirm_file);
        let mut child = Command::new(&program)
            .args(&arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not start the installer engine: {error}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            let mut password = request.password.clone();
            password.push('\n');
            let _ = stdin.write_all(password.as_bytes());
        }

        let (sender, receiver) = mpsc::channel();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let confirm_file = confirm_file.to_path_buf();

        thread::spawn(move || {
            let stderr_sender = sender.clone();
            let stderr_reader = stderr.map(|stderr| {
                thread::spawn(move || {
                    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                        let _ = stderr_sender.send(InstallEvent::Log(line));
                    }
                })
            });

            if let Some(stdout) = stdout {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let (percent, message) = parse_progress_line(&line);
                    match percent {
                        Some(percent) => {
                            let _ = sender.send(InstallEvent::Progress { percent, message });
                        }
                        None => {
                            let _ = sender.send(InstallEvent::Log(message));
                        }
                    }
                }
            }

            let status = child.wait();
            if let Some(reader) = stderr_reader {
                let _ = reader.join();
            }
            let _ = fs::remove_file(&confirm_file);
            let event = match status {
                Ok(status) if status.success() => InstallEvent::Finished {
                    success: true,
                    detail: "Installation finished.".to_owned(),
                },
                Ok(status) => InstallEvent::Finished {
                    success: false,
                    detail: format!("The installer engine exited with {status}."),
                },
                Err(error) => InstallEvent::Finished {
                    success: false,
                    detail: format!("Could not wait for the installer engine: {error}"),
                },
            };
            let _ = sender.send(event);
        });

        Ok(receiver)
    }
}

/// Unique one-time confirmation path for this installer process.
pub fn confirmation_path() -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    PathBuf::from(format!(
        "/tmp/marklinux-installer-{}-{nonce}-{sequence}.confirm",
        std::process::id()
    ))
}

/// Write the one-time ERASE token with owner-only permissions.
pub fn write_confirmation_token(path: &Path) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("Could not create the erase confirmation token: {error}"))?;
    file.write_all(format!("{CONFIRM_TOKEN}\n").as_bytes())
        .map_err(|error| format!("Could not write the erase confirmation token: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("Could not flush the erase confirmation token: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InstallRequest;
    use std::os::unix::fs::PermissionsExt;

    fn request() -> InstallRequest {
        InstallRequest {
            disk_path: "/dev/sda".to_owned(),
            disk_size_bytes: 64 * 1024 * 1024 * 1024,
            username: "mark".to_owned(),
            full_name: "Mark User".to_owned(),
            password: "a very secret password".to_owned(),
            timezone: "UTC".to_owned(),
            keyboard_layout: "us".to_owned(),
            performance_profile: "Balanced".to_owned(),
            filesystem: "btrfs".to_owned(),
            include_swap: true,
            hostname: "marklinux".to_owned(),
        }
    }

    fn backend() -> InstallerBackend {
        InstallerBackend {
            program: PathBuf::from("/usr/bin/python3"),
            prefix: Vec::new(),
            script: PathBuf::from("/usr/share/marklinux/installer/install.py"),
        }
    }

    #[test]
    fn direct_command_runs_the_engine_script_first() {
        let (program, arguments) = backend().command(&request(), Path::new("/tmp/mark.confirm"));
        assert_eq!(program, PathBuf::from("/usr/bin/python3"));
        assert_eq!(
            arguments.first().map(String::as_str),
            Some("/usr/share/marklinux/installer/install.py")
        );
        assert!(arguments.iter().any(|value| value == "--disk"));
        assert!(arguments.iter().any(|value| value == "/dev/sda"));
        assert!(arguments.iter().any(|value| value == "--filesystem"));
        assert!(arguments.iter().any(|value| value == "btrfs"));
    }

    #[test]
    fn privileged_command_uses_the_existing_polkit_wrapper() {
        let backend = InstallerBackend {
            program: PathBuf::from("/usr/bin/pkexec"),
            prefix: vec![PathBuf::from("/usr/local/bin/mark-install")],
            script: PathBuf::from("/usr/share/marklinux/installer/install.py"),
        };
        let (program, arguments) = backend.command(&request(), Path::new("/tmp/mark.confirm"));
        assert_eq!(program, PathBuf::from("/usr/bin/pkexec"));
        assert_eq!(
            arguments.first().map(String::as_str),
            Some("/usr/local/bin/mark-install")
        );
        assert!(
            !arguments
                .iter()
                .any(|value| value == "/usr/share/marklinux/installer/install.py")
        );
    }

    #[test]
    fn command_keeps_the_password_out_of_argv() {
        let base = request();
        let (_, arguments) = backend().command(&base, Path::new("/tmp/mark.confirm"));
        assert!(!arguments.iter().any(|value| value == &base.password));
        assert!(arguments.iter().any(|value| value == "--password-stdin"));
    }

    #[test]
    fn confirmation_token_round_trips_without_extra_access() {
        let path = std::env::temp_dir().join(format!(
            "mark-installer-token-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        write_confirmation_token(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "ERASE\n");
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn confirmation_path_is_unique_and_scoped() {
        let first = confirmation_path();
        let second = confirmation_path();
        assert_ne!(first, second);
        assert!(first.starts_with("/tmp/"));
    }
}
