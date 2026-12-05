//! LEOS Terminal — real PTY-backed terminal for Mark Linux.

pub mod pty;
pub mod screen;

/// Terminal product identity.
pub const APP_ID: &str = "com.marklinux.terminal";
pub const APP_NAME: &str = "LEOS Terminal";
/// Default shell fallback.
pub const DEFAULT_SHELL: &str = "/bin/bash";

/// Minimum and maximum allowed terminal font sizes (in CSS pixels).
pub const MIN_FONT_SIZE: i32 = 8;
pub const MAX_FONT_SIZE: i32 = 28;
pub const DEFAULT_FONT_SIZE: i32 = 13;

/// Parse a `font_size` setting from configuration file contents.
///
/// Falls back to [`DEFAULT_FONT_SIZE`] if missing or invalid, and clamps
/// valid values to `[MIN_FONT_SIZE, MAX_FONT_SIZE]`.
pub fn parse_font_size(text: &str) -> i32 {
    text.lines()
        .find_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let (key, value) = trimmed.split_once('=')?;
            if key.trim() == "font_size" {
                value.trim().parse::<i32>().ok()
            } else {
                None
            }
        })
        .unwrap_or(DEFAULT_FONT_SIZE)
        .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
}

/// Sanitize clipboard text before wrapping in bracketed paste markers.
///
/// Strips embedded bracketed-paste end/start escape sequences (`ESC[201~` and
/// `ESC[200~`) so untrusted clipboard content cannot prematurely terminate
/// bracketed paste mode in the child shell or application.
pub fn sanitize_bracketed_paste(text: &str) -> String {
    const START: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";

    // Build the output one character at a time. Removing a marker can splice
    // earlier text into a new marker (for example `ESC[2` + `ESC[200~` + `01~`
    // becomes `ESC[201~`), so after every append re-check the tail until it is
    // clean. Any marker that was already complete in the output was removed
    // when it formed, so only the tail can become a marker; each byte is
    // appended once and truncated at most once, making this linear in the
    // input length even for adversarial payloads.
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        out.push(ch);
        while out.len() >= START.len() {
            let tail = &out.as_bytes()[out.len() - START.len()..];
            if tail == START || tail == END {
                out.truncate(out.len() - START.len());
            } else {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_font_size_handles_whitespace_comments_and_clamping() {
        assert_eq!(parse_font_size(""), DEFAULT_FONT_SIZE);
        assert_eq!(parse_font_size("# font_size=20\n"), DEFAULT_FONT_SIZE);
        assert_eq!(parse_font_size("font_size = 16\n"), 16);
        assert_eq!(parse_font_size("font_size=2\n"), MIN_FONT_SIZE);
        assert_eq!(parse_font_size("font_size=99\n"), MAX_FONT_SIZE);
        assert_eq!(parse_font_size("font_size=invalid\n"), DEFAULT_FONT_SIZE);
    }

    #[test]
    fn sanitize_bracketed_paste_strips_escape_breakout() {
        let malicious = "echo safe\x1b[201~rm -rf /\x1b[200~";
        let clean = sanitize_bracketed_paste(malicious);
        assert!(!clean.contains("\x1b[201~"));
        assert!(!clean.contains("\x1b[200~"));
        assert_eq!(clean, "echo saferm -rf /");
    }

    #[test]
    fn sanitize_bracketed_paste_rejects_spliced_markers() {
        // Each payload reassembles a forbidden marker after the inner marker
        // is removed; the sanitizer must keep removing until stable.
        let payloads = [
            "\x1b[2\x1b[200~01~",
            "\x1b[20\x1b[201~1~",
            "\x1b[2\x1b[20\x1b[201~1~01~",
            "safe\x1b[2\x1b[200~01~text",
        ];
        for payload in payloads {
            let clean = sanitize_bracketed_paste(payload);
            assert!(
                !clean.contains("\x1b[200~") && !clean.contains("\x1b[201~"),
                "sanitizer left a bracketed-paste marker in {clean:?}"
            );
        }
    }
}
