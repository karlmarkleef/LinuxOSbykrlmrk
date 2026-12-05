//! PTY allocation and child process management for LEOS Terminal.
//!
//! The terminal owns the master side of a pseudo-terminal and runs the user's
//! shell as its child. Both reads and writes on the master FD are non-blocking
//! so the GTK main loop never stalls, with an internal write queue to prevent
//! data loss on `WouldBlock` (`EAGAIN`).

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Maximum number of bytes drained from the PTY in a single
/// [`read_available`](Pty::read_available) call.
///
/// Capping per-call reads prevents a burst of PTY output from blocking the
/// GTK main loop for too long; remaining bytes are drained on subsequent
/// polls.
const MAX_READ_BYTES: usize = 65_536;

/// Maximum bytes retained in the non-blocking write queue.
///
/// The queue holds input the child has not read yet. A process that stops
/// reading its input must not be able to grow the queue without bound; bytes
/// beyond this limit are discarded.
pub const MAX_WRITE_QUEUE: usize = 4 * 1024 * 1024;

/// Maximum time to wait for `POLLOUT` in synchronous [`Pty::write_all`].
const WRITE_POLL_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum time to wait for graceful `SIGHUP` exit before escalating to `SIGKILL`.
const TERMINATE_GRACE_PERIOD: Duration = Duration::from_millis(50);

/// Return the session id of `pid` by parsing `/proc/<pid>/stat`.
///
/// Field 6 is the session id. The `comm` field (field 2) is parenthesised and
/// may contain spaces, so parsing starts after the final `)`.
fn process_session_id(pid: libc::pid_t) -> Option<libc::pid_t> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close = stat.rfind(')')?;
    let mut fields = stat[close + 1..].split_whitespace();
    let _state = fields.next()?;
    let _ppid = fields.next()?;
    let _pgrp = fields.next()?;
    fields.next()?.parse().ok()
}

/// All live processes that belong to the session led by `session`.
///
/// Job control places background jobs in their own process groups, so
/// `killpg(session)` is not sufficient to terminate an entire terminal session.
fn session_pids(session: libc::pid_t) -> Vec<libc::pid_t> {
    let mut pids = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<libc::pid_t>() else {
            continue;
        };
        if pid > 0 && process_session_id(pid) == Some(session) {
            pids.push(pid);
        }
    }
    pids
}

fn signal_session(session: libc::pid_t, signal: libc::c_int) {
    for pid in session_pids(session) {
        unsafe {
            libc::kill(pid, signal);
        }
    }
}

/// A running shell attached to a pseudo-terminal.
pub struct Pty {
    master: File,
    child: Child,
    eof: bool,
    terminated: bool,
    write_queue: VecDeque<u8>,
}

impl Pty {
    /// Spawn `shell` attached to a new pseudo-terminal of size `cols` x `rows`.
    pub fn spawn(shell: &str, cols: u16, rows: u16) -> io::Result<Self> {
        if shell.is_empty() || shell.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid shell path",
            ));
        }

        let master_fd =
            unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
        if master_fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // From here on the fd is owned by `master`.
        let master = unsafe { File::from_raw_fd(master_fd) };

        if unsafe { libc::grantpt(master_fd) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe { libc::unlockpt(master_fd) } != 0 {
            return Err(io::Error::last_os_error());
        }

        let mut name = [0i8; 128];
        let rc = unsafe { libc::ptsname_r(master_fd, name.as_mut_ptr(), name.len()) };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
        let slave_path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
            .to_string_lossy()
            .into_owned();

        // `O_NOCTTY` keeps the parent from accidentally acquiring the slave as
        // its controlling terminal when the app is launched as a session leader
        // without one. The child explicitly claims it via `TIOCSCTTY`.
        let slave = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(&slave_path)?;
        let winsize = libc::winsize {
            ws_row: rows.max(1),
            ws_col: cols.max(1),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        if unsafe { libc::ioctl(slave.as_raw_fd(), libc::TIOCSWINSZ, &winsize) } == -1 {
            return Err(io::Error::last_os_error());
        }

        let mut command = Command::new(shell);
        command
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave));
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "leos-terminal");
        if let Some(home) = std::env::var_os("HOME").filter(|h| Path::new(h).is_dir()) {
            command.current_dir(home);
        }
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                if libc::ioctl(0, libc::TIOCSCTTY, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn()?;

        // Non-blocking I/O on the master side.
        unsafe {
            let flags = libc::fcntl(master_fd, libc::F_GETFL);
            if flags < 0 || libc::fcntl(master_fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
                let error = io::Error::last_os_error();
                // Do not leave the just-spawned shell running without an owner.
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }

        Ok(Self {
            master,
            child,
            eof: false,
            terminated: false,
            write_queue: VecDeque::new(),
        })
    }

    /// Read bytes currently available without blocking, appending them to `out`.
    ///
    /// Returns `Ok(0)` when the child has closed the PTY or no bytes are ready.
    /// Reads are capped at [`MAX_READ_BYTES`] per call so a burst of PTY
    /// output cannot starve the GTK main loop.
    pub fn read_available(&mut self, out: &mut Vec<u8>) -> io::Result<usize> {
        if self.eof {
            return Ok(0);
        }
        let mut buffer = [0u8; 8192];
        let mut total = 0;
        loop {
            if total >= MAX_READ_BYTES {
                break;
            }
            let remaining = MAX_READ_BYTES - total;
            let chunk = remaining.min(buffer.len());
            match self.master.read(&mut buffer[..chunk]) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(n) => {
                    out.extend_from_slice(&buffer[..n]);
                    total += n;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                // When the slave side of the PTY is closed (child exited),
                // reading from master returns EIO. Treat as EOF, not error.
                Err(error) if error.raw_os_error() == Some(libc::EIO) => {
                    self.eof = true;
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(total)
    }

    /// Queue input bytes for non-blocking transmission and flush immediately as
    /// much as the kernel PTY buffer accepts without blocking.
    ///
    /// Any remaining bytes stay queued and should be drained via
    /// [`flush_writes`](Pty::flush_writes) on subsequent polls.
    pub fn queue_write(&mut self, data: &[u8]) -> io::Result<()> {
        if self.eof || data.is_empty() {
            return Ok(());
        }
        let room = MAX_WRITE_QUEUE.saturating_sub(self.write_queue.len());
        if room == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "pty write queue is full",
            ));
        }
        let accepted = data.len().min(room);
        self.write_queue.extend(&data[..accepted]);
        self.flush_writes().map(|_| ())
    }

    /// Number of bytes currently waiting in the non-blocking write queue.
    pub fn pending_write_bytes(&self) -> usize {
        self.write_queue.len()
    }

    /// Drain pending queued writes to the non-blocking PTY master.
    ///
    /// Returns `Ok(true)` if the queue is now empty, or `Ok(false)` if the PTY
    /// master returned `WouldBlock` and more bytes remain queued.
    pub fn flush_writes(&mut self) -> io::Result<bool> {
        while !self.write_queue.is_empty() {
            let (head, _) = self.write_queue.as_slices();
            if head.is_empty() {
                self.write_queue.make_contiguous();
                continue;
            }
            match self.master.write(head) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "pty write returned 0",
                    ));
                }
                Ok(n) => {
                    self.write_queue.drain(..n);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }

    /// True if there are unsent bytes waiting in the non-blocking write queue.
    pub fn has_pending_writes(&self) -> bool {
        !self.write_queue.is_empty()
    }

    /// Write all bytes synchronously, waiting for `POLLOUT` if the non-blocking
    /// master temporarily returns `WouldBlock`.
    pub fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.write_queue.extend(data);
        let deadline = Instant::now() + WRITE_POLL_TIMEOUT;
        loop {
            if self.flush_writes()? {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for PTY master writable",
                ));
            }
            let slice_ms = remaining.as_millis().min(50) as libc::c_int;
            let mut pfd = libc::pollfd {
                fd: self.master.as_raw_fd(),
                events: libc::POLLOUT,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, slice_ms.max(1)) };
            if rc < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            if pfd.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "PTY master closed during write",
                ));
            }
        }
    }

    /// Propagate a new character grid to the kernel.
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let winsize = libc::winsize {
            ws_row: rows.max(1),
            ws_col: cols.max(1),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let rc = unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &winsize) };
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Non-blocking child status check.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Terminate the child shell and its entire PTY process group.
    ///
    /// Sends `SIGHUP` to the process group first so the shell can propagate
    /// hangup to its jobs, then escalates to `SIGKILL` on the process group
    /// after a brief grace period, and finally reaps the child to avoid
    /// zombies or orphaned subprocesses.
    ///
    /// Returns `true` if the child exited/was reaped cleanly.
    pub fn terminate(&mut self) -> bool {
        if self.terminated {
            return true;
        }
        self.write_queue.clear();
        let pid = self.child.id() as libc::pid_t;
        let mut reaped = matches!(self.child.try_wait(), Ok(Some(_)));

        if pid > 0 {
            // `setsid()` in `pre_exec` made `pid` the session leader. Signal
            // every process in that session, not just the shell's process
            // group: interactive shells put each job in its own group, and
            // some shells do not forward SIGHUP to those jobs.
            signal_session(pid, libc::SIGHUP);
            unsafe {
                libc::killpg(pid, libc::SIGHUP);
            }

            if reaped {
                // The shell is already gone; give its jobs a moment to react.
                std::thread::sleep(Duration::from_millis(20));
            } else {
                let deadline = Instant::now() + TERMINATE_GRACE_PERIOD;
                while Instant::now() < deadline {
                    if let Ok(Some(_)) = self.child.try_wait() {
                        reaped = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            }

            // Kill any session process that survived the hangup.
            signal_session(pid, libc::SIGKILL);
            unsafe {
                libc::killpg(pid, libc::SIGKILL);
            }
        }

        let _ = self.child.kill();
        let waited = self.child.wait().is_ok();
        let success = reaped || waited;
        self.terminated = success;
        success
    }

    /// True once the PTY has reached EOF.
    pub fn is_eof(&self) -> bool {
        self.eof
    }

    /// Master fd, for diagnostics.
    pub fn master_fd(&self) -> RawFd {
        self.master.as_raw_fd()
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Put the PTY into raw input mode so tests count only the bytes the child
    /// writes back. Without `ICANON`, a large paste is not held until newline.
    fn set_raw_input(pty: &Pty) {
        unsafe {
            let mut termios: libc::termios = std::mem::zeroed();
            assert_eq!(libc::tcgetattr(pty.master_fd(), &mut termios), 0);
            termios.c_lflag &= !(libc::ECHO | libc::ICANON);
            termios.c_iflag &= !(libc::ICRNL | libc::IXON);
            assert_eq!(libc::tcsetattr(pty.master_fd(), libc::TCSANOW, &termios), 0);
        }
    }

    #[test]
    fn spawn_rejects_missing_or_invalid_shell() {
        assert!(Pty::spawn("", 80, 24).is_err());
        assert!(Pty::spawn("/bin/\0bash", 80, 24).is_err());
        assert!(Pty::spawn("/nonexistent/leos-shell-missing", 80, 24).is_err());
    }

    #[test]
    fn echo_child_produces_output() {
        let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn pty");
        pty.write_all(b"printf 'leos-marker\\n'; exit\n").unwrap();
        let mut collected = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let read = pty.read_available(&mut collected).unwrap();
            if read == 0 && pty.is_eof() {
                break;
            }
            if String::from_utf8_lossy(&collected).contains("leos-marker") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let text = String::from_utf8_lossy(&collected);
        assert!(text.contains("leos-marker"), "unexpected output: {text:?}");
    }

    #[test]
    fn resize_updates_window_size() {
        let pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn pty");
        pty.resize(120, 40).expect("resize");
    }

    #[test]
    fn terminate_returns_bool_and_cleans_up() {
        let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn pty");
        pty.write_all(b"exit\n").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(pty.terminate());
    }

    #[test]
    fn read_available_eio_becomes_eof() {
        let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn pty");
        pty.write_all(b"exit\n").unwrap();
        let mut out = Vec::new();
        for _ in 0..200 {
            let r = pty.read_available(&mut out);
            if let Err(err) = r {
                panic!("read_available returned error instead of EOF: {err:?}");
            }
            if pty.is_eof() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(pty.is_eof(), "EOF not detected after child exit");
    }

    #[test]
    fn read_available_returns_available_bytes() {
        let mut pty = Pty::spawn("/bin/cat", 80, 24).expect("spawn cat");
        set_raw_input(&pty);
        let mut payload = vec![b'X'; 4095];
        payload.push(b'\n');
        pty.write_all(&payload).unwrap();
        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let _ = pty.read_available(&mut out).unwrap();
            if out.iter().filter(|&&b| b == b'X').count() >= 4095 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let x_count = out.iter().filter(|&&b| b == b'X').count();
        assert_eq!(x_count, 4095, "expected 4095 echoed bytes, got {x_count}");
        assert!(!pty.is_eof());
    }

    #[test]
    fn queue_write_buffers_large_payload_without_dropping() {
        let mut pty = Pty::spawn("/bin/cat", 80, 24).expect("spawn cat");
        set_raw_input(&pty);
        let payload = format!("{}\n", "Z".repeat(32_768));
        pty.queue_write(payload.as_bytes()).expect("queue_write");
        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let _ = pty.flush_writes();
            let _ = pty.read_available(&mut out);
            if out.iter().filter(|&&b| b == b'Z').count() >= 32_768 && !pty.has_pending_writes() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(out.iter().filter(|&&b| b == b'Z').count(), 32_768);
        assert!(!pty.has_pending_writes());
    }

    #[test]
    fn try_wait_reaps_shell_while_grandchild_holds_pty() {
        let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn sh");
        // The background sleep inherits the slave and keeps the PTY open after
        // the shell exits, so EOF is not observed; the shell must still be reaped.
        pty.write_all(b"sleep 30 &\nexit\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut status = None;
        while Instant::now() < deadline {
            if let Ok(Some(exit)) = pty.try_wait() {
                status = Some(exit);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(status.is_some(), "shell was not reaped after exit");
        assert!(!pty.is_eof(), "grandchild unexpectedly closed the PTY");
        assert!(pty.terminate());
    }

    #[test]
    fn read_available_respects_max_bytes() {
        const {
            assert!(MAX_READ_BYTES > 0);
            assert!(MAX_READ_BYTES >= 4096);
        }

        let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn sh");
        set_raw_input(&pty);
        pty.write_all(b"exec yes X\n").expect("start yes");
        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && out.len() < MAX_READ_BYTES * 2 {
            let read = pty.read_available(&mut out).expect("read yes output");
            assert!(
                read <= MAX_READ_BYTES,
                "read_available returned {read} bytes, exceeding the {MAX_READ_BYTES}-byte cap"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!out.is_empty(), "no output collected from yes");
        assert!(pty.terminate());
    }
}
