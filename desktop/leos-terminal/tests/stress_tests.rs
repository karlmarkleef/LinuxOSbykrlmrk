//! Bounded adversarial and resource stress tests for LEOS Terminal.
//!
//! These tests exercise the GTK-free terminal model and PTY layer. Graphical
//! widget behavior is verified separately in a real display session.

use std::time::{Duration, Instant};

use leos_terminal::pty::{Pty, MAX_WRITE_QUEUE};
use leos_terminal::sanitize_bracketed_paste;
use leos_terminal::screen::{Terminal, DEFAULT_SCROLLBACK, MAX_PENDING_RESPONSES};

fn set_raw_input(pty: &Pty) {
    unsafe {
        let mut termios: libc::termios = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(pty.master_fd(), &mut termios), 0);
        termios.c_lflag &= !(libc::ECHO | libc::ICANON);
        termios.c_iflag &= !(libc::ICRNL | libc::IXON);
        assert_eq!(libc::tcsetattr(pty.master_fd(), libc::TCSANOW, &termios), 0);
    }
}

fn read_until(pty: &mut Pty, needle: &str, timeout: Duration) -> Vec<u8> {
    let mut out = Vec::new();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let _ = pty.read_available(&mut out);
        if String::from_utf8_lossy(&out).contains(needle) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    out
}

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .map(|entries| entries.count())
        .unwrap_or(0)
}

/// Deterministic xorshift so failures are reproducible.
fn next_random(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

#[test]
fn terminal_model_survives_adversarial_byte_and_resize_stress() {
    let mut term = Terminal::new(80, 24);
    let mut state = 0x5eed_1234_9876_abcd_u64;
    let corpus: &[&[u8]] = &[
        b"\x1b[31;44m",
        b"\x1b[38;2;1;2;3m",
        b"\x1b[?1049h",
        b"\x1b[?1049l",
        b"\x1b[?2004h",
        b"\x1b[3J",
        b"\x1b[2J",
        b"\x1b[999;999H",
        b"\x1b[999L\x1b[999M",
        b"\x1b]2;stress-title\x07",
        "Tiếng Việt 한글 😀\u{0301}".as_bytes(),
    ];

    for round in 0..200 {
        let mut chunk = Vec::with_capacity(4096);
        for _ in 0..4096 {
            let value = next_random(&mut state);
            chunk.push((value & 0xff) as u8);
        }
        term.feed(&chunk);
        term.feed(corpus[round % corpus.len()]);

        if round % 17 == 0 {
            let cols = ((next_random(&mut state) % 160) + 1) as usize;
            let rows = ((next_random(&mut state) % 60) + 1) as usize;
            term.resize(cols, rows);
            assert_eq!(term.cols(), cols);
            assert_eq!(term.rows(), rows);
        }

        let _ = term.render();
        let _ = term.render_grid_with_cursor();
        let _ = term.render_scrollback_range(0..term.scrollback_len());
        let _ = term.take_responses();
        let cursor = term.cursor();
        assert!(cursor.row < term.rows());
        assert!(cursor.col < term.cols());
    }

    assert!(term.scrollback_len() <= DEFAULT_SCROLLBACK);
}

#[test]
fn scrollback_stays_bounded_under_large_output() {
    let mut term = Terminal::new(80, 24);
    let filler = "x".repeat(70);
    for i in 0..20_000 {
        term.feed(format!("{i:05} {filler}\r\n").as_bytes());
    }
    assert!(term.scrollback_len() <= DEFAULT_SCROLLBACK);
    assert_eq!(term.scrollback_len(), DEFAULT_SCROLLBACK);
    let rendered = term.render();
    assert_eq!(rendered.len(), term.scrollback_len() + term.rows());
    assert!(term.scrolled_out() >= 19_000);
}

#[test]
fn multiple_pty_sessions_are_independent() {
    let mut sessions = Vec::new();
    for i in 0..4 {
        let pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn sh");
        set_raw_input(&pty);
        sessions.push((i, pty));
    }
    for (i, pty) in &mut sessions {
        pty.write_all(format!("echo MARKER_{i}\n").as_bytes())
            .expect("write marker");
    }
    for (i, pty) in &mut sessions {
        let out = read_until(pty, &format!("MARKER_{i}"), Duration::from_secs(3));
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains(&format!("MARKER_{i}")), "missing marker {i}");
        for other in 0..4 {
            if other != *i {
                assert!(
                    !text.contains(&format!("MARKER_{other}")),
                    "session {i} leaked output from session {other}"
                );
            }
        }
    }
    for (_, pty) in &mut sessions {
        assert!(pty.terminate());
    }
}

#[test]
fn repeated_spawn_and_terminate_does_not_leak_file_descriptors() {
    let before = fd_count();
    for _ in 0..25 {
        let mut pty = Pty::spawn("/bin/true", 80, 24).expect("spawn true");
        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline && !pty.is_eof() {
            let _ = pty.read_available(&mut out);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(pty.terminate());
    }
    let after = fd_count();
    assert!(
        after <= before + 2,
        "file descriptors grew from {before} to {after} across 25 PTY lifecycles"
    );
}

#[test]
fn large_paste_through_write_queue_is_not_dropped() {
    let mut pty = Pty::spawn("/bin/cat", 80, 24).expect("spawn cat");
    set_raw_input(&pty);
    let payload = format!("{}\n", "Q".repeat(131_072));
    pty.queue_write(payload.as_bytes()).expect("queue paste");
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let _ = pty.flush_writes();
        let _ = pty.read_available(&mut out);
        if out.iter().filter(|&&b| b == b'Q').count() >= 131_072 && !pty.has_pending_writes() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(out.iter().filter(|&&b| b == b'Q').count(), 131_072);
    assert!(!pty.has_pending_writes());
    assert!(pty.terminate());
}

#[test]
fn resize_stress_keeps_cursor_and_render_invariants() {
    let mut term = Terminal::new(80, 24);
    term.feed(b"initial content\r\n");
    let mut state = 0x1234_5678_9abc_def0_u64;
    for _ in 0..200 {
        let cols = ((next_random(&mut state) % 200) + 1) as usize;
        let rows = ((next_random(&mut state) % 70) + 1) as usize;
        term.resize(cols, rows);
        term.feed("abc 한글 😀\x1b[31mred\x1b[0m\r\n".as_bytes());
        let cursor = term.cursor();
        assert!(cursor.row < rows, "cursor row {} >= {}", cursor.row, rows);
        assert!(cursor.col < cols, "cursor col {} >= {}", cursor.col, cols);
        assert_eq!(term.render().len(), term.scrollback_len() + rows);
    }
}

#[test]
fn bracketed_paste_sanitizer_strips_large_injected_payloads() {
    let mut payload = String::from("echo safe");
    for _ in 0..10_000 {
        payload.push_str("x\x1b[201~rm -rf /\x1b[200~z");
    }
    let clean = sanitize_bracketed_paste(&payload);
    assert!(!clean.contains("\x1b[201~"));
    assert!(!clean.contains("\x1b[200~"));
    assert!(clean.starts_with("echo safe"));
}

#[test]
fn write_queue_stays_bounded_when_child_stops_reading() {
    let mut pty = Pty::spawn("/bin/sh", 80, 24).expect("spawn shell");
    pty.write_all(b"sleep 60\n").expect("start sleep");
    std::thread::sleep(Duration::from_millis(250));
    let chunk = vec![b'x'; 8192];
    let mut saw_cap = false;
    for _ in 0..2_000 {
        if pty.pending_write_bytes() >= MAX_WRITE_QUEUE {
            saw_cap = true;
            break;
        }
        let _ = pty.queue_write(&chunk);
    }
    assert!(saw_cap, "write queue never reached its bound");
    assert!(pty.pending_write_bytes() <= MAX_WRITE_QUEUE);
    pty.terminate();
}

#[test]
fn title_and_response_flood_is_handled() {
    let mut term = Terminal::new(80, 24);
    for _ in 0..5_000 {
        term.feed(b"\x1b]2;flood-title\x07\x1b[6n");
    }
    assert_eq!(term.title(), "flood-title");
    let responses = term.take_responses();
    // The queue is deliberately bounded: a process that floods DSR queries
    // without reading replies must not grow memory without limit.
    assert_eq!(responses.len(), MAX_PENDING_RESPONSES);
    assert!(responses.iter().all(|r| r.starts_with(b"\x1b[")));
    assert!(term.take_responses().is_empty());
}
