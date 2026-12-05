//! Reproduction and regression tests for LEOS Terminal defects (M4.16.9).

use std::time::{Duration, Instant};

use leos_terminal::pty::Pty;
use leos_terminal::screen::{Color, Terminal};

fn render_plain_lines(term: &Terminal) -> Vec<String> {
    term.render()
        .into_iter()
        .map(|runs| runs.into_iter().map(|r| r.text).collect::<String>())
        .collect()
}

/// Put the PTY into raw input mode so byte counts reflect only child output.
fn set_raw_input(pty: &Pty) {
    unsafe {
        let mut termios: libc::termios = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(pty.master_fd(), &mut termios), 0);
        termios.c_lflag &= !(libc::ECHO | libc::ICANON);
        termios.c_iflag &= !(libc::ICRNL | libc::IXON);
        assert_eq!(libc::tcsetattr(pty.master_fd(), libc::TCSANOW, &termios), 0);
    }
}

/// Return true if `pid` still has a `/proc` entry (running or zombie).
fn process_entry_exists(pid: i32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

#[test]
fn repro_d002_auto_wrap_single_width() {
    let mut term = Terminal::new(10, 3);
    term.feed(b"0123456789abc");
    let lines = render_plain_lines(&term);
    assert_eq!(lines[0], "0123456789");
    assert_eq!(lines[1], "abc");
}

#[test]
fn repro_d003_large_nonblocking_write_does_not_drop_bytes() {
    let mut pty = Pty::spawn("/bin/cat", 80, 24).expect("spawn cat");
    set_raw_input(&pty);
    // 16 KiB exceeds the Linux 4 KiB PTY line buffer and triggers EAGAIN/WouldBlock
    // if write_all does not handle non-blocking retries/buffering.
    let payload = format!("{}\n", "A".repeat(16_384));
    pty.write_all(payload.as_bytes())
        .expect("large write_all must not fail with WouldBlock");
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let _ = pty.read_available(&mut out);
        if out.iter().filter(|&&b| b == b'A').count() >= 16_384 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let count = out.iter().filter(|&&b| b == b'A').count();
    assert_eq!(count, 16_384, "lost or duplicated bytes in large PTY write");
}

#[test]
fn repro_d004_bracketed_paste_decset_2004() {
    let mut term = Terminal::new(20, 4);
    assert!(!term.is_bracketed_paste_active());
    term.feed(b"\x1b[?2004h");
    assert!(
        term.is_bracketed_paste_active(),
        "DECSET 2004h must activate bracketed paste mode"
    );
    term.feed(b"\x1b[?2004l");
    assert!(
        !term.is_bracketed_paste_active(),
        "DECRST 2004l must deactivate bracketed paste mode"
    );
}

#[test]
fn repro_d005_alt_screen_resize_no_panic() {
    let mut term = Terminal::new(10, 4);
    term.feed(b"primary");
    term.feed(b"\x1b[?1049h");
    term.resize(12, 8);
    term.feed(b"\x1b[?1049l");
    term.feed(b"\x1b[J");
    assert_eq!(term.cols(), 12);
    assert_eq!(term.rows(), 8);
}

#[test]
fn repro_d005_csi_insert_line_outside_scroll_region() {
    let mut term = Terminal::new(10, 5);
    term.feed(b"r0\r\nr1\r\nr2\r\nr3\r\nr4");
    // Set scroll region to rows 2..4 (1-based), move cursor to row 1 (outside), then CSI L.
    term.feed(b"\x1b[2;4r\x1b[1;1H\x1b[L");
    let lines = render_plain_lines(&term);
    assert_eq!(lines[0], "r0");
    assert_eq!(lines[1], "r1");
    assert_eq!(lines[4], "r4");
}

fn observe_background_pid(pty: &mut Pty) -> i32 {
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let _ = pty.read_available(&mut out);
        let text = String::from_utf8_lossy(&out);
        for (pos, _) in text.match_indices("READY:") {
            let rest = &text[pos + 6..];
            if let Some(nl) = rest.find('\n') {
                if let Ok(pid) = rest[..nl].trim().parse::<i32>() {
                    return pid;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("background child PID not observed; output was {out:?}");
}

fn assert_process_reaped(pid: i32) {
    std::thread::sleep(Duration::from_millis(250));
    if process_entry_exists(pid) {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        unsafe {
            libc::kill(pid, libc::SIGKILL);
        }
        panic!("process {pid} survived Pty::terminate() (stat: {stat:?})");
    }
}

#[test]
fn repro_d007_terminate_cleans_process_group_no_orphans() {
    let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn sh");
    pty.write_all(b"(sleep 30) &\necho READY:$!\n").unwrap();
    let child_pid = observe_background_pid(&mut pty);
    assert!(pty.terminate(), "terminate must succeed");
    assert_process_reaped(child_pid);
}

#[test]
fn repro_d007_interactive_bash_terminate_no_orphans() {
    let mut pty = Pty::spawn("/bin/bash", 80, 24).expect("spawn bash");
    pty.write_all(b"sleep 30 &\necho READY:$!\n").unwrap();
    let child_pid = observe_background_pid(&mut pty);
    assert!(pty.terminate(), "terminate must succeed");
    assert_process_reaped(child_pid);
}

#[test]
fn repro_d010_vietnamese_nfd_combining_marks_preserved() {
    let mut term = Terminal::new(20, 3);
    let nfd = "Vie\u{0323}\u{0302}t Nam";
    term.feed(nfd.as_bytes());
    let lines = render_plain_lines(&term);
    assert_eq!(lines[0], nfd);
}

#[test]
fn repro_d010_wide_char_partial_overwrite_clears_pair() {
    let mut term = Terminal::new(10, 2);
    term.feed("한글".as_bytes());
    // Overwrite column 2 (1-based, the trailing half of '한') with 'X'.
    term.feed(b"\x1b[1;2HX");
    let lines = render_plain_lines(&term);
    assert_eq!(lines[0], " X글");
}

#[test]
fn repro_d015_csi_cup_respects_non_decom_origin() {
    let mut term = Terminal::new(10, 6);
    term.feed(b"\x1b[3;5r\x1b[1;1HX");
    let lines = render_plain_lines(&term);
    assert_eq!(lines[0], "X");
    assert_eq!(lines[2], "");
}

#[test]
fn repro_d016_esc8_repeated_restore_preserved() {
    let mut term = Terminal::new(10, 3);
    term.feed(b"\x1b[2;3H\x1b7\x1b[1;1H\x1b8A\x1b[1;1H\x1b8B");
    let lines = render_plain_lines(&term);
    assert_eq!(lines[1], "  B");
}

#[test]
fn repro_d018_trailing_colored_spaces_preserved() {
    let mut term = Terminal::new(10, 2);
    term.feed(b"\x1b[44m   ");
    let rendered = term.render();
    assert!(
        !rendered[0].is_empty(),
        "colored trailing spaces were stripped"
    );
    assert_eq!(rendered[0][0].text, "   ");
    assert_eq!(rendered[0][0].attrs.bg, Color::Indexed(4));
}
