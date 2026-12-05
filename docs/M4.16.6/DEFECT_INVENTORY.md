# M4.16.6 LEOS Terminal - Defect Inventory

## Phase A - Source Audit Results

### Critical Issues

| ID | Component | Severity | Description |
|----|-----------|----------|-------------|
| T-001 | PTY Spawn | Critical | `Pty::spawn()` calls `std::process::exit(1)` on shell spawn failure instead of showing error dialog |
| T-002 | Tab Close | High | Tab close via `Ctrl+Shift+W` doesn't explicitly terminate PTY before removal; relies on Drop which may not run immediately due to Rc references |
| T-003 | Paste Mode | High | No bracketed paste mode (ESC[200~/ESC[201~) - pasting multi-line text can execute commands unexpectedly |
| T-004 | Timer CPU | High | 16ms timer polls ALL tabs (including inactive) at 60fps - wastes CPU |
| T-005 | Error Handling | Critical | `Pty::spawn()` exits process on failure instead of graceful error handling |
| T-006 | Tab Label | Medium | Tab label never updates with terminal title (always "Terminal") |
| T-007 | Copy/Paste | Medium | No bracketed paste mode; paste can execute commands accidentally; no visual feedback for copy |
| T-008 | CSS Provider | Medium | `install_terminal_css` creates new CssProvider on each font change without removing old one |
| T-009 | Timer Polls All Tabs | High | 16ms timer polls ALL tabs every frame, even inactive ones |
| T-010 | Resize Logic | Medium | Resize only triggers when view size > 50px; no handling of initial size |
| T-011 | Scrollback Memory | Medium | `render()` rebuilds entire TextBuffer from scrollback+grid every frame - O(n) for 5000 lines |
| T-012 | PTY Exit Handling | Medium | `try_wait()` only checked during poll; process exit may not be handled until next poll |
| T-013 | Scrollback Limit | Medium | 5000 lines hardcoded; not configurable |
| T-014 | Missing Tests | Low | Only 14 screen tests + 2 pty tests; no integration tests |
| T-015 | Missing Features | Low | No search, bracketed paste, URL detection, tab rename, session persistence, split panes |
| T-016 | Drop Cleanup | Medium | PTY Drop calls terminate() but tabs may hold Rc references delaying cleanup |
| T-017 | Tab Close with Process | High | Closing tab doesn't wait for child process to exit; kills immediately |
| T-018 | TextView Selection | Medium | No double-click word selection, triple-click line selection |
| T-019 | Paste Bracket | High | No bracketed paste mode implementation |
| T-020 | Font Size CSS | Medium | New CssProvider created on each font change without cleanup |
| T-021 | Clipboard Feedback | Low | No visual feedback when copy succeeds |
| T-022 | Default Shell | Low | Falls back to `/bin/bash` but doesn't verify it exists |
| T-023 | Working Directory | Low | Uses HOME but doesn't track cwd changes in shell |
| T-024 | Signal Handling | Low | No SIGCHLD handler; relies on polling |

---

## Phase B - Scrolling/Scrollback Fixes Needed

The M4.16.5 fix preserves scroll position when user scrolls up, but there are edge cases:

1. **Resize while scrolled up**: The `render()` preserves position, but resize changes page_size/upper which may invalidate saved position
2. **New output while scrolled up**: The fix preserves position, but if follow=true (at bottom), it scrolls to bottom correctly
3. **Tab switch**: Each tab has independent ScrolledWindow, so position should be preserved per tab
3. **Resize while at bottom**: `follow=true` should maintain bottom position

---

## Phase C - Terminal Core Reliability Fixes Needed

1. **PTY Spawn Error Handling**: Replace `std::process::exit(1)` with proper error dialog
2. **PTY Cleanup**: Ensure proper cleanup on tab close
3. **Bracketed Paste**: Implement ESC[200~/ESC[201~
4. **Process Exit Handling**: Improve `try_wait()` handling
4. **Timer Optimization**: Only poll active tab, or use event-driven approach
5. **Tab Close**: Graceful shutdown with process wait

---

## Phase F - Test Requirements

Need to add tests for:
- PTY initialization and error cases
- Bash startup and command execution
- ANSI sequence parsing (colors, cursor movement, scrolling)
- Scrollback preservation
- Tab isolation
- Resize handling
- Clipboard operations
- Configuration loading

---

## Fix Priority Order

1. T-001, T-005: PTY spawn error handling (critical - crashes app)
2. T-002, T-017: Tab close with process (high - data loss risk)
3. T-003, T-019: Bracketed paste (high - security/execution risk)
4. T-004, T-009: Timer optimization (high - CPU waste)
5. T-006: Tab label update (medium - usability)
6. T-007: Copy/paste improvements (medium)
6. T-008: CSS provider leak (medium)
6. T-010: Resize logic (medium)
6. T-011: Scrollback rendering optimization (medium)
6. T-012: PTY exit handling (medium)
6. T-013: Configurable scrollback (low)
6. T-020: Font CSS cleanup (low)
7. T-014, T-015: Tests and missing features (ongoing)
