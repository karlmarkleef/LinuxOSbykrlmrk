//! Terminal screen model and ANSI/VT parser.
//!
//! The model tracks a primary and an alternate screen, a scrollback buffer, a
//! scroll region, and the current graphic rendition. It is deliberately free of
//! GTK types so it can be unit-tested without a display.

use std::collections::VecDeque;
use std::ops::Range;

use vte::{Params, Perform};

/// Default number of scrollback lines retained per terminal.
pub const DEFAULT_SCROLLBACK: usize = 5_000;

/// Maximum combining marks attached to a single cell to bound memory usage.
const MAX_COMBINING_PER_CELL: usize = 16;

/// Maximum lines affected by a single CSI repeat count (e.g. `CSI L/M/S/T`).
const MAX_CSI_LINES: usize = 4_096;

/// Maximum number of characters retained from an OSC 0/2 title.
const MAX_TITLE_LEN: usize = 512;

/// Maximum number of terminal-to-application responses retained while waiting
/// for the UI to drain them.
///
/// A process that continuously queries DSR/DA without reading replies must not
/// be able to grow this queue without bound. Replies are small and fixed-size,
/// so a count limit also bounds total memory.
pub const MAX_PENDING_RESPONSES: usize = 64;

/// A colour in the terminal palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// Graphic rendition for one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Attrs {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
    pub strike: bool,
}

/// One character cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub attrs: Attrs,
    /// True for the trailing half of a double-width character.
    pub wide_tail: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            attrs: Attrs::default(),
            wide_tail: false,
        }
    }
}

/// One screen/scrollback row with sparse combining-mark storage.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    cells: Vec<Cell>,
    /// Sparse combining marks `(col, ch)` so normal ASCII/NFC rows allocate nothing extra.
    combining: Vec<(usize, char)>,
}

impl Row {
    fn new(cols: usize, fill: Cell) -> Self {
        Self {
            cells: vec![fill; cols],
            combining: Vec::new(),
        }
    }

    fn clear_combining_at(&mut self, col: usize) {
        self.combining.retain(|&(c, _)| c != col);
    }

    fn clear_combining_range(&mut self, start: usize, end: usize) {
        self.combining.retain(|&(c, _)| c < start || c >= end);
    }

    fn push_combining(&mut self, col: usize, ch: char) {
        let existing = self.combining.iter().filter(|&&(c, _)| c == col).count();
        if existing < MAX_COMBINING_PER_CELL {
            self.combining.push((col, ch));
        }
    }

    /// Clear `col` and repair any double-width pair overlapping `col`.
    fn clear_cell(&mut self, col: usize, blank: Cell) {
        let len = self.cells.len();
        if col >= len {
            return;
        }
        if self.cells[col].wide_tail && col > 0 {
            self.cells[col - 1] = Cell {
                ch: ' ',
                attrs: self.cells[col - 1].attrs,
                wide_tail: false,
            };
            self.clear_combining_at(col - 1);
        }
        if col + 1 < len && self.cells[col + 1].wide_tail {
            self.cells[col + 1] = Cell {
                ch: ' ',
                attrs: self.cells[col + 1].attrs,
                wide_tail: false,
            };
            self.clear_combining_at(col + 1);
        }
        self.cells[col] = blank;
        self.clear_combining_at(col);
    }

    fn resize(&mut self, cols: usize, blank: Cell) {
        let old_len = self.cells.len();
        if cols < old_len && cols > 0 && self.cells[cols].wide_tail {
            // The trailing half of a wide char at `cols - 1` was truncated off.
            self.cells[cols - 1] = blank;
            self.clear_combining_at(cols - 1);
        }
        self.cells.resize(cols, blank);
        self.combining.retain(|&(c, _)| c < cols);
    }

    fn remove_col(&mut self, col: usize, blank: Cell) {
        let len = self.cells.len();
        if col >= len {
            return;
        }
        self.clear_cell(col, blank);
        self.cells.remove(col);
        self.cells.push(blank);
        self.combining.retain_mut(|(c, _)| {
            if *c == col {
                false
            } else {
                if *c > col {
                    *c -= 1;
                }
                true
            }
        });
    }

    fn insert_col(&mut self, col: usize, blank: Cell) {
        let len = self.cells.len();
        if col >= len {
            return;
        }
        // Inserting at the trailing half of a double-width character used to
        // leave the tail in place with a blanked-out lead. Clear the whole
        // pair so no orphaned wide cell survives the shift.
        if self.cells[col].wide_tail {
            if col > 0 {
                self.cells[col - 1] = blank;
                self.clear_combining_at(col - 1);
            }
            self.cells[col] = blank;
            self.clear_combining_at(col);
        }
        self.cells.insert(col, blank);
        self.cells.truncate(len);
        // Truncation at the right edge can remove the trailing half of a wide
        // character while its lead shifts into the last kept column. Blank the
        // orphaned lead so every wide lead still has a tail.
        if self
            .cells
            .last()
            .is_some_and(|cell| char_width(cell.ch) == 2 && !cell.wide_tail)
        {
            self.cells[len - 1] = blank;
            self.clear_combining_at(len - 1);
        }
        self.combining.retain_mut(|(c, _)| {
            if *c >= col {
                *c += 1;
            }
            *c < len
        });
    }
}

/// A run of cells sharing one rendition, ready for rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub attrs: Attrs,
}

/// One rendered line.
pub type RenderedLine = Vec<Run>;

/// Terminal cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
    pub visible: bool,
}

/// Scroll region (inclusive rows).
#[derive(Debug, Clone, Copy)]
struct Region {
    top: usize,
    bottom: usize,
}

/// Saved cursor state `(row, col, attrs, origin_mode)`.
type SavedCursor = (usize, usize, Attrs, bool);

/// Terminal screen state.
pub struct Terminal {
    cols: usize,
    rows: usize,
    grid: Vec<Row>,
    scrollback: VecDeque<Row>,
    scrollback_limit: usize,
    cursor: Cursor,
    saved: Option<SavedCursor>,
    region: Region,
    attrs: Attrs,
    title: String,
    alt: Option<Vec<Row>>,
    alt_saved: Option<SavedCursor>,
    last_printed: char,
    pub bell_count: u64,
    /// Set when the visible content changed since the last render.
    dirty: bool,
    /// Number of lines pushed into scrollback (monotonic counter for the UI).
    scrolled: usize,
    /// Monotonic counter bumped on structural resets (resize, alt-screen, CSI 3 J, RIS).
    epoch: u64,
    /// Deferred wrap when a character filled the last column.
    pending_wrap: bool,
    /// DECAWM (CSI ? 7 h/l): auto-wrap at right margin.
    auto_wrap: bool,
    /// DECOM (CSI ? 6 h/l): origin mode relative to scroll region.
    origin_mode: bool,
    /// True while DECSET 2004 bracketed paste mode is enabled by the application.
    bracketed_paste_active: bool,
    /// Outbound terminal responses (e.g. DSR/CPR) queued for the PTY.
    responses: Vec<Vec<u8>>,
    /// Parser retained so escape sequences split across reads stay intact.
    parser: Option<vte::Parser>,
}

impl Terminal {
    /// Create a terminal with the given geometry.
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cols,
            rows,
            grid: (0..rows).map(|_| Row::new(cols, Cell::default())).collect(),
            scrollback: VecDeque::new(),
            scrollback_limit: DEFAULT_SCROLLBACK,
            cursor: Cursor {
                row: 0,
                col: 0,
                visible: true,
            },
            saved: None,
            region: Region {
                top: 0,
                bottom: rows - 1,
            },
            attrs: Attrs::default(),
            title: "Terminal".to_owned(),
            alt: None,
            alt_saved: None,
            last_printed: ' ',
            bell_count: 0,
            dirty: true,
            scrolled: 0,
            epoch: 0,
            pending_wrap: false,
            auto_wrap: true,
            origin_mode: false,
            bracketed_paste_active: false,
            responses: Vec::new(),
            parser: None,
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn is_alt_screen(&self) -> bool {
        self.alt.is_some()
    }

    pub fn scrollback_limit(&self) -> usize {
        self.scrollback_limit
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Drain pending terminal-to-application responses (such as CPR `\x1b[row;colR`).
    pub fn take_responses(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.responses)
    }

    /// Queue one terminal-to-application response, dropping it once
    /// [`MAX_PENDING_RESPONSES`] replies are already waiting.
    fn push_response(&mut self, bytes: Vec<u8>) {
        if self.responses.len() < MAX_PENDING_RESPONSES {
            self.responses.push(bytes);
        }
    }

    /// Resize the terminal, preserving active content and resizing any alt screen.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }

        // On primary screen shrink, scroll top rows above the cursor into scrollback
        // so the prompt/cursor stays visible instead of being truncated away.
        if self.alt.is_none() && rows < self.rows && self.cursor.row >= rows {
            let overflow = (self.cursor.row + 1 - rows).min(self.grid.len());
            for _ in 0..overflow {
                let removed = self.grid.remove(0);
                self.push_scrollback(removed);
            }
            self.cursor.row = self.cursor.row.saturating_sub(overflow);
        }

        for line in &mut self.grid {
            line.resize(cols, Cell::default());
        }
        if self.grid.len() < rows {
            let needed = rows - self.grid.len();
            self.grid
                .extend((0..needed).map(|_| Row::new(cols, Cell::default())));
        } else {
            self.grid.truncate(rows);
        }

        if let Some(alt_grid) = &mut self.alt {
            for line in alt_grid.iter_mut() {
                line.resize(cols, Cell::default());
            }
            if alt_grid.len() < rows {
                let needed = rows - alt_grid.len();
                alt_grid.extend((0..needed).map(|_| Row::new(cols, Cell::default())));
            } else {
                alt_grid.truncate(rows);
            }
        }

        self.cols = cols;
        self.rows = rows;
        self.region = Region {
            top: 0,
            bottom: rows - 1,
        };
        self.cursor.row = self.cursor.row.min(rows - 1);
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.pending_wrap = false;
        self.epoch += 1;
        self.dirty = true;
    }

    /// Feed raw bytes from the PTY through the parser.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut parser = self.parser.take().unwrap_or_default();
        for &byte in bytes {
            parser.advance(self, byte);
        }
        self.parser = Some(parser);
    }

    /// Take the dirty flag.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Non-destructively check whether visible content changed since last render.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Scrollback line count.
    pub fn scrollback_len(&self) -> usize {
        self.scrollback.len()
    }

    /// Total lines scrolled out (used by the UI to track incremental appends).
    pub fn scrolled_out(&self) -> usize {
        self.scrolled
    }

    /// True while DECSET 2004 bracketed paste mode is active.
    pub fn is_bracketed_paste_active(&self) -> bool {
        self.bracketed_paste_active
    }

    /// Render the full buffer (scrollback + visible grid) as styled runs.
    pub fn render(&self) -> Vec<RenderedLine> {
        let mut lines: Vec<RenderedLine> = Vec::with_capacity(self.scrollback.len() + self.rows);
        for line in &self.scrollback {
            lines.push(render_row(line, None));
        }
        for line in &self.grid {
            lines.push(render_row(line, None));
        }
        lines
    }

    /// Render a slice of scrollback lines (for incremental UI updates).
    pub fn render_scrollback_range(&self, range: Range<usize>) -> Vec<RenderedLine> {
        let end = range.end.min(self.scrollback.len());
        let start = range.start.min(end);
        self.scrollback
            .range(start..end)
            .map(|row| render_row(row, None))
            .collect()
    }

    /// Render only the visible grid, highlighting the cursor cell when visible.
    pub fn render_grid_with_cursor(&self) -> Vec<RenderedLine> {
        let cursor_row = if self.cursor.visible {
            Some(self.cursor.row.min(self.rows.saturating_sub(1)))
        } else {
            None
        };
        let cursor_col = self.cursor.col.min(self.cols.saturating_sub(1));
        self.grid
            .iter()
            .enumerate()
            .map(|(r, row)| {
                let c = if cursor_row == Some(r) {
                    Some(cursor_col)
                } else {
                    None
                };
                render_row(row, c)
            })
            .collect()
    }

    fn blank(&self) -> Cell {
        Cell {
            attrs: self.attrs,
            ..Cell::default()
        }
    }

    fn blank_row(&self) -> Row {
        Row::new(self.cols, self.blank())
    }

    fn push_scrollback(&mut self, line: Row) {
        if self.scrollback_limit == 0 {
            return;
        }
        self.scrollback.push_back(line);
        while self.scrollback.len() > self.scrollback_limit {
            self.scrollback.pop_front();
        }
        self.scrolled += 1;
    }

    fn clear_line_from(&mut self, row: usize, col: usize) {
        let blank = self.blank();
        if let Some(line) = self.grid.get_mut(row) {
            if col < line.cells.len() {
                // Repair wide char split at `col`.
                if line.cells[col].wide_tail && col > 0 {
                    line.clear_cell(col - 1, blank);
                }
                for cell in line.cells.iter_mut().skip(col) {
                    *cell = blank;
                }
                line.clear_combining_range(col, line.cells.len());
            }
        }
    }

    fn clear_line_to(&mut self, row: usize, col: usize) {
        let blank = self.blank();
        if let Some(line) = self.grid.get_mut(row) {
            let end = (col + 1).min(line.cells.len());
            if end < line.cells.len() && line.cells[end].wide_tail {
                line.cells[end] = blank;
                line.clear_combining_at(end);
            }
            for cell in line.cells.iter_mut().take(end) {
                *cell = blank;
            }
            line.clear_combining_range(0, end);
        }
    }

    fn enter_alt(&mut self, clear: bool, save_cursor: bool) {
        if save_cursor {
            self.alt_saved = Some((
                self.cursor.row,
                self.cursor.col,
                self.attrs,
                self.origin_mode,
            ));
        }
        if self.alt.is_none() {
            let blank_grid = (0..self.rows).map(|_| self.blank_row()).collect();
            // The alternate buffer is separate from the primary buffer. Old
            // alternate contents are not retained across sessions, so entry
            // always starts blank; showing the primary grid here (the previous
            // `clone()` behaviour for DECSET 47) was incorrect.
            let previous = std::mem::replace(&mut self.grid, blank_grid);
            self.alt = Some(previous);
            self.region = Region {
                top: 0,
                bottom: self.rows - 1,
            };
            self.pending_wrap = false;
            self.epoch += 1;
        } else if clear {
            self.grid = (0..self.rows).map(|_| self.blank_row()).collect();
            self.pending_wrap = false;
            self.epoch += 1;
        }
    }

    fn leave_alt(&mut self, restore_cursor: bool) {
        if let Some(mut previous) = self.alt.take() {
            for row in &mut previous {
                row.resize(self.cols, Cell::default());
            }
            if previous.len() < self.rows {
                let needed = self.rows - previous.len();
                previous.extend((0..needed).map(|_| Row::new(self.cols, Cell::default())));
            } else {
                previous.truncate(self.rows);
            }
            self.grid = previous;
            self.region = Region {
                top: 0,
                bottom: self.rows - 1,
            };
            self.pending_wrap = false;
            self.epoch += 1;
        }
        if restore_cursor {
            if let Some((row, col, attrs, origin)) = self.alt_saved.take() {
                self.cursor.row = row.min(self.rows - 1);
                self.cursor.col = col.min(self.cols - 1);
                self.attrs = attrs;
                self.origin_mode = origin;
            }
        }
    }

    fn linefeed(&mut self) {
        self.pending_wrap = false;
        let bottom = self.region.bottom.min(self.rows - 1);
        let top = self.region.top.min(bottom);
        if self.cursor.row == bottom {
            let removed = self.grid.remove(top);
            if top == 0 && self.alt.is_none() {
                self.push_scrollback(removed);
            }
            self.grid.insert(bottom, self.blank_row());
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
        self.dirty = true;
    }

    fn reverse_index(&mut self) {
        self.pending_wrap = false;
        let bottom = self.region.bottom.min(self.rows - 1);
        let top = self.region.top.min(bottom);
        if self.cursor.row == top {
            self.grid.remove(bottom);
            self.grid.insert(top, self.blank_row());
        } else if self.cursor.row > 0 {
            self.cursor.row -= 1;
        }
        self.dirty = true;
    }

    fn carriage_return(&mut self) {
        self.pending_wrap = false;
        self.cursor.col = 0;
        self.dirty = true;
    }

    fn put_char(&mut self, ch: char) {
        if ch == '\0' {
            return;
        }
        let width = char_width(ch);
        if width == 0 {
            let row_idx = self.cursor.row;
            let mut target = if self.pending_wrap {
                self.cols - 1
            } else if self.cursor.col > 0 {
                self.cursor.col - 1
            } else {
                return;
            };
            if let Some(line) = self.grid.get_mut(row_idx) {
                if line.cells[target].wide_tail && target > 0 {
                    target -= 1;
                }
                line.push_combining(target, ch);
                self.dirty = true;
            }
            return;
        }

        if self.pending_wrap {
            self.pending_wrap = false;
            if self.auto_wrap {
                self.cursor.col = 0;
                self.linefeed();
            }
        }

        if width == 2 && self.cols >= 2 && self.cursor.col + 1 >= self.cols {
            if self.auto_wrap {
                let row = self.cursor.row;
                let col = self.cursor.col;
                let blank = self.blank();
                if let Some(line) = self.grid.get_mut(row) {
                    line.clear_cell(col, blank);
                }
                self.cursor.col = 0;
                self.linefeed();
            } else {
                return;
            }
        }

        let effective_width = if width == 2 && self.cols == 1 {
            1
        } else {
            width
        };

        let row = self.cursor.row;
        let col = self.cursor.col.min(self.cols - 1);
        let blank = self.blank();
        let attrs = self.attrs;
        if let Some(line) = self.grid.get_mut(row) {
            line.clear_cell(col, blank);
            if effective_width == 2 && col + 1 < self.cols {
                line.clear_cell(col + 1, blank);
            }
            line.cells[col] = Cell {
                ch,
                attrs,
                wide_tail: false,
            };
            if effective_width == 2 && col + 1 < self.cols {
                line.cells[col + 1] = Cell {
                    ch: ' ',
                    attrs,
                    wide_tail: true,
                };
            }
        }
        self.last_printed = ch;
        if col + effective_width >= self.cols {
            self.cursor.col = self.cols - 1;
            if self.auto_wrap {
                self.pending_wrap = true;
            }
        } else {
            self.cursor.col = col + effective_width;
        }
        self.dirty = true;
    }

    fn erase_display(&mut self, mode: u16) {
        self.pending_wrap = false;
        match mode {
            0 => {
                self.clear_line_from(self.cursor.row, self.cursor.col);
                for row in self.cursor.row + 1..self.rows {
                    self.grid[row] = self.blank_row();
                }
            }
            1 => {
                for row in 0..self.cursor.row {
                    self.grid[row] = self.blank_row();
                }
                self.clear_line_to(self.cursor.row, self.cursor.col);
            }
            2 => {
                for row in 0..self.rows {
                    self.grid[row] = self.blank_row();
                }
            }
            // `CSI 3 J` erases saved scrollback lines only; it must not clear
            // the visible screen (that is `CSI 2 J`).
            3 => {
                self.scrollback.clear();
                self.epoch += 1;
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn erase_line(&mut self, mode: u16) {
        self.pending_wrap = false;
        match mode {
            0 => self.clear_line_from(self.cursor.row, self.cursor.col),
            1 => self.clear_line_to(self.cursor.row, self.cursor.col),
            2 => {
                let blank_row = self.blank_row();
                if let Some(line) = self.grid.get_mut(self.cursor.row) {
                    *line = blank_row;
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// Apply one colon-separated SGR subparameter group (e.g. `4:0` or
    /// `38:2::255:0:0`).
    fn sgr_colon_group(&mut self, group: &[u16]) {
        let Some(&code) = group.first() else {
            return;
        };
        match code {
            0 => self.attrs = Attrs::default(),
            1 => self.attrs.bold = true,
            2 => self.attrs.dim = true,
            3 => self.attrs.italic = true,
            4 => {
                // `4:0` disables underline; `4:1`..`4:5` select an underline
                // style, which this renderer draws as a single underline.
                self.attrs.underline = group.get(1).copied().unwrap_or(1) != 0;
            }
            7 => self.attrs.inverse = true,
            9 => self.attrs.strike = true,
            22 => {
                self.attrs.bold = false;
                self.attrs.dim = false;
            }
            23 => self.attrs.italic = false,
            24 => self.attrs.underline = false,
            27 => self.attrs.inverse = false,
            29 => self.attrs.strike = false,
            30..=37 => self.attrs.fg = Color::Indexed((code - 30) as u8),
            38 => self.sgr_colon_color(group, true),
            39 => self.attrs.fg = Color::Default,
            40..=47 => self.attrs.bg = Color::Indexed((code - 40) as u8),
            48 => self.sgr_colon_color(group, false),
            49 => self.attrs.bg = Color::Default,
            90..=97 => self.attrs.fg = Color::Indexed((code - 90 + 8) as u8),
            100..=107 => self.attrs.bg = Color::Indexed((code - 100 + 8) as u8),
            _ => {}
        }
    }

    /// Apply a colon-form extended colour: `38:5:n`, `38:2:r:g:b`, or
    /// `38:2:<colorspace>:r:g:b`.
    fn sgr_colon_color(&mut self, group: &[u16], foreground: bool) {
        let Some(&mode) = group.get(1) else {
            return;
        };
        let color = match mode {
            5 => {
                let index = group.get(2).copied().unwrap_or(0).min(255) as u8;
                Color::Indexed(index)
            }
            2 => {
                // ITU T.416 allows an optional colour-space identifier after
                // the mode. With six fields the third field is that identifier;
                // with five fields the RGB triple starts immediately.
                let base = if group.len() >= 6 { 3 } else { 2 };
                let r = group.get(base).copied().unwrap_or(0).min(255) as u8;
                let g = group.get(base + 1).copied().unwrap_or(0).min(255) as u8;
                let b = group.get(base + 2).copied().unwrap_or(0).min(255) as u8;
                Color::Rgb(r, g, b)
            }
            _ => return,
        };
        if foreground {
            self.attrs.fg = color;
        } else {
            self.attrs.bg = color;
        }
    }

    /// Consume the separate parameter groups that follow `38`/`48` in the
    /// semicolon form and return how many were consumed.
    fn sgr_semicolon_color(&mut self, groups: &[&[u16]], index: usize, foreground: bool) -> usize {
        let Some(&mode) = groups.get(index).and_then(|group| group.first()) else {
            return 0;
        };
        let (color, consumed) = match mode {
            5 => {
                let n = groups
                    .get(index + 1)
                    .and_then(|group| group.first())
                    .copied()
                    .unwrap_or(0);
                (Color::Indexed(n.min(255) as u8), 2)
            }
            2 => {
                let r = groups
                    .get(index + 1)
                    .and_then(|group| group.first())
                    .copied()
                    .unwrap_or(0);
                let g = groups
                    .get(index + 2)
                    .and_then(|group| group.first())
                    .copied()
                    .unwrap_or(0);
                let b = groups
                    .get(index + 3)
                    .and_then(|group| group.first())
                    .copied()
                    .unwrap_or(0);
                (
                    Color::Rgb(r.min(255) as u8, g.min(255) as u8, b.min(255) as u8),
                    4,
                )
            }
            _ => return 0,
        };
        if foreground {
            self.attrs.fg = color;
        } else {
            self.attrs.bg = color;
        }
        consumed
    }

    fn sgr(&mut self, params: &Params) {
        let groups: Vec<&[u16]> = params.iter().collect();
        if groups.is_empty() {
            self.attrs = Attrs::default();
            return;
        }
        let mut i = 0;
        while i < groups.len() {
            let group = groups[i];
            let Some(&value) = group.first() else {
                i += 1;
                continue;
            };
            if group.len() > 1 {
                self.sgr_colon_group(group);
                i += 1;
                continue;
            }
            match value {
                0 => self.attrs = Attrs::default(),
                1 => self.attrs.bold = true,
                2 => self.attrs.dim = true,
                3 => self.attrs.italic = true,
                4 => self.attrs.underline = true,
                7 => self.attrs.inverse = true,
                9 => self.attrs.strike = true,
                22 => {
                    self.attrs.bold = false;
                    self.attrs.dim = false;
                }
                23 => self.attrs.italic = false,
                24 => self.attrs.underline = false,
                27 => self.attrs.inverse = false,
                29 => self.attrs.strike = false,
                30..=37 => self.attrs.fg = Color::Indexed((value - 30) as u8),
                38 => {
                    i += self.sgr_semicolon_color(&groups, i + 1, true);
                }
                39 => self.attrs.fg = Color::Default,
                40..=47 => self.attrs.bg = Color::Indexed((value - 40) as u8),
                48 => {
                    i += self.sgr_semicolon_color(&groups, i + 1, false);
                }
                49 => self.attrs.bg = Color::Default,
                90..=97 => self.attrs.fg = Color::Indexed((value - 90 + 8) as u8),
                100..=107 => self.attrs.bg = Color::Indexed((value - 100 + 8) as u8),
                _ => {}
            }
            i += 1;
        }
    }

    fn reset(&mut self) {
        self.grid = (0..self.rows)
            .map(|_| Row::new(self.cols, Cell::default()))
            .collect();
        self.attrs = Attrs::default();
        self.cursor = Cursor {
            row: 0,
            col: 0,
            visible: true,
        };
        self.saved = None;
        self.alt = None;
        self.alt_saved = None;
        self.region = Region {
            top: 0,
            bottom: self.rows - 1,
        };
        self.pending_wrap = false;
        self.auto_wrap = true;
        self.origin_mode = false;
        self.bracketed_paste_active = false;
        self.last_printed = ' ';
        self.epoch += 1;
        self.dirty = true;
    }
}

impl Perform for Terminal {
    fn print(&mut self, c: char) {
        self.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x07 => {
                self.bell_count += 1;
            }
            0x08 => {
                self.pending_wrap = false;
                if self.cursor.col > 0 {
                    self.cursor.col -= 1;
                }
                self.dirty = true;
            }
            0x09 => {
                self.pending_wrap = false;
                let next = (self.cursor.col / 8 + 1) * 8;
                self.cursor.col = next.min(self.cols - 1);
                self.dirty = true;
            }
            0x0a..=0x0c => {
                self.linefeed();
                if byte == 0x0c {
                    self.cursor.col = 0;
                }
            }
            0x0d => self.carriage_return(),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let intermediate = intermediates.first().copied();
        let private = intermediate == Some(b'?');
        if let Some(marker) = intermediate {
            if marker != b'?' {
                // Secondary device attributes are the only `>` sequence we
                // answer. Other intermediate-marked sequences (notably xterm
                // `CSI > 4 ; 2 m` modifyOtherKeys) must not be parsed as SGR.
                if marker == b'>' && action == 'c' {
                    self.push_response(b"\x1b[>0;1;0c".to_vec());
                }
                return;
            }
        }
        // SGR needs the original parameter groups: colon subparameters such as
        // `4:0` or `38:2::R:G:B` must not be flattened into separate SGR codes.
        if action == 'm' {
            self.sgr(params);
            self.dirty = true;
            return;
        }
        let mut values: [u16; 32] = [0; 32];
        let mut len = 0usize;
        for group in params.iter() {
            for &v in group {
                if len < values.len() {
                    values[len] = v;
                    len += 1;
                }
            }
        }
        let values = &values[..len];
        let first = values.first().copied().unwrap_or(0);
        match action {
            'A' => {
                self.pending_wrap = false;
                let n = first.max(1) as usize;
                let min_row = if self.origin_mode { self.region.top } else { 0 };
                self.cursor.row = self.cursor.row.saturating_sub(n).max(min_row);
            }
            'B' | 'e' => {
                self.pending_wrap = false;
                let n = first.max(1) as usize;
                let max_row = if self.origin_mode {
                    self.region.bottom.min(self.rows - 1)
                } else {
                    self.rows - 1
                };
                self.cursor.row = (self.cursor.row + n).min(max_row);
            }
            'C' | 'a' => {
                self.pending_wrap = false;
                let n = first.max(1) as usize;
                self.cursor.col = (self.cursor.col + n).min(self.cols - 1);
            }
            'D' => {
                self.pending_wrap = false;
                let n = first.max(1) as usize;
                self.cursor.col = self.cursor.col.saturating_sub(n);
            }
            'E' => {
                self.pending_wrap = false;
                let n = first.max(1) as usize;
                let max_row = if self.origin_mode {
                    self.region.bottom.min(self.rows - 1)
                } else {
                    self.rows - 1
                };
                self.cursor.row = (self.cursor.row + n).min(max_row);
                self.cursor.col = 0;
            }
            'F' => {
                self.pending_wrap = false;
                let n = first.max(1) as usize;
                let min_row = if self.origin_mode { self.region.top } else { 0 };
                self.cursor.row = self.cursor.row.saturating_sub(n).max(min_row);
                self.cursor.col = 0;
            }
            'G' | '`' => {
                self.pending_wrap = false;
                let col = first.max(1) as usize - 1;
                self.cursor.col = col.min(self.cols - 1);
            }
            'H' | 'f' => {
                self.pending_wrap = false;
                let row_arg = values.first().copied().unwrap_or(1).max(1) as usize - 1;
                let col_arg = values.get(1).copied().unwrap_or(1).max(1) as usize - 1;
                let row = if self.origin_mode {
                    let bottom = self.region.bottom.min(self.rows - 1);
                    let top = self.region.top.min(bottom);
                    (row_arg + top).min(bottom)
                } else {
                    row_arg.min(self.rows - 1)
                };
                self.cursor.row = row;
                self.cursor.col = col_arg.min(self.cols - 1);
            }
            'J' => self.erase_display(first),
            'K' => self.erase_line(first),
            'L' => {
                self.pending_wrap = false;
                let bottom = self.region.bottom.min(self.rows - 1);
                let top = self.region.top.min(bottom);
                if self.cursor.row >= top && self.cursor.row <= bottom {
                    let max_n = (bottom - self.cursor.row + 1).min(MAX_CSI_LINES);
                    let n = (first.max(1) as usize).min(max_n);
                    for _ in 0..n {
                        self.grid.remove(bottom);
                        self.grid.insert(self.cursor.row, self.blank_row());
                    }
                }
            }
            'M' => {
                self.pending_wrap = false;
                let bottom = self.region.bottom.min(self.rows - 1);
                let top = self.region.top.min(bottom);
                if self.cursor.row >= top && self.cursor.row <= bottom {
                    let max_n = (bottom - self.cursor.row + 1).min(MAX_CSI_LINES);
                    let n = (first.max(1) as usize).min(max_n);
                    for _ in 0..n {
                        self.grid.remove(self.cursor.row);
                        self.grid.insert(bottom, self.blank_row());
                    }
                }
            }
            'P' => {
                self.pending_wrap = false;
                let blank = self.blank();
                let col = self.cursor.col;
                if let Some(line) = self.grid.get_mut(self.cursor.row) {
                    let max_n = self.cols.saturating_sub(col);
                    let n = (first.max(1) as usize).min(max_n);
                    for _ in 0..n {
                        line.remove_col(col, blank);
                    }
                }
            }
            '@' => {
                self.pending_wrap = false;
                let blank = self.blank();
                let col = self.cursor.col;
                if let Some(line) = self.grid.get_mut(self.cursor.row) {
                    let max_n = self.cols.saturating_sub(col);
                    let n = (first.max(1) as usize).min(max_n);
                    for _ in 0..n {
                        line.insert_col(col, blank);
                    }
                }
            }
            'S' => {
                self.pending_wrap = false;
                let bottom = self.region.bottom.min(self.rows - 1);
                let top = self.region.top.min(bottom);
                let max_n = (bottom - top + 1).min(MAX_CSI_LINES);
                let n = (first.max(1) as usize).min(max_n);
                for _ in 0..n {
                    let removed = self.grid.remove(top);
                    if top == 0 && self.alt.is_none() {
                        self.push_scrollback(removed);
                    }
                    self.grid.insert(bottom, self.blank_row());
                }
            }
            'T' => {
                self.pending_wrap = false;
                let bottom = self.region.bottom.min(self.rows - 1);
                let top = self.region.top.min(bottom);
                let max_n = (bottom - top + 1).min(MAX_CSI_LINES);
                let n = (first.max(1) as usize).min(max_n);
                for _ in 0..n {
                    self.grid.remove(bottom);
                    self.grid.insert(top, self.blank_row());
                }
            }
            'X' => {
                self.pending_wrap = false;
                let n = (first.max(1) as usize).min(self.cols);
                let blank = self.blank();
                let col = self.cursor.col;
                if let Some(line) = self.grid.get_mut(self.cursor.row) {
                    let end = (col + n).min(line.cells.len());
                    for c in col..end {
                        line.clear_cell(c, blank);
                    }
                }
            }
            'd' => {
                self.pending_wrap = false;
                let row_arg = first.max(1) as usize - 1;
                // VPA is relative to the scroll region while DECOM is active.
                let row = if self.origin_mode {
                    let top = self.region.top.min(self.rows - 1);
                    let bottom = self.region.bottom.min(self.rows - 1);
                    (top + row_arg).min(bottom)
                } else {
                    row_arg.min(self.rows - 1)
                };
                self.cursor.row = row;
            }
            'r' => {
                self.pending_wrap = false;
                let top = values.first().copied().unwrap_or(1).max(1) as usize - 1;
                let bottom = values.get(1).copied().unwrap_or(self.rows as u16).max(1) as usize - 1;
                let top = top.min(self.rows - 1);
                let bottom = bottom.min(self.rows - 1);
                if top < bottom {
                    self.region = Region { top, bottom };
                    self.cursor.row = if self.origin_mode { top } else { 0 };
                    self.cursor.col = 0;
                }
            }
            // Primary device attributes (DA1). Applications such as vim query
            // this at startup; without a reply they can stall or degrade.
            'c' if !private => self.push_response(b"\x1b[?1;2c".to_vec()),
            'h' | 'l' => {
                let enable = action == 'h';
                for value in values {
                    match (private, value) {
                        (true, 6) => {
                            self.origin_mode = enable;
                            self.pending_wrap = false;
                            self.cursor.row = if enable {
                                self.region.top.min(self.rows - 1)
                            } else {
                                0
                            };
                            self.cursor.col = 0;
                        }
                        (true, 7) => self.auto_wrap = enable,
                        (true, 25) => self.cursor.visible = enable,
                        (true, 47) => {
                            if enable {
                                self.enter_alt(false, false);
                            } else {
                                self.leave_alt(false);
                            }
                        }
                        (true, 1047) => {
                            if enable {
                                self.enter_alt(true, false);
                            } else {
                                self.leave_alt(false);
                            }
                        }
                        (true, 1049) => {
                            if enable {
                                self.enter_alt(true, true);
                            } else {
                                self.leave_alt(true);
                            }
                        }
                        (true, 2004) => self.bracketed_paste_active = enable,
                        _ => {}
                    }
                }
            }
            'n' if !private => match first {
                5 => self.push_response(b"\x1b[0n".to_vec()),
                6 => {
                    // CPR reports coordinates relative to the scroll region
                    // while DECOM (origin mode) is active.
                    let row = if self.origin_mode {
                        self.cursor.row.saturating_sub(self.region.top) + 1
                    } else {
                        self.cursor.row + 1
                    };
                    let col = self.cursor.col + 1;
                    self.push_response(format!("\x1b[{row};{col}R").into_bytes());
                }
                _ => {}
            },
            's' => {
                self.saved = Some((
                    self.cursor.row,
                    self.cursor.col,
                    self.attrs,
                    self.origin_mode,
                ));
            }
            'u' => {
                self.pending_wrap = false;
                if let Some((row, col, attrs, origin)) = self.saved {
                    self.cursor.row = row.min(self.rows - 1);
                    self.cursor.col = col.min(self.cols - 1);
                    self.attrs = attrs;
                    self.origin_mode = origin;
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        if intermediates.first() == Some(&b'#') {
            return;
        }
        match byte {
            b'7' => {
                self.saved = Some((
                    self.cursor.row,
                    self.cursor.col,
                    self.attrs,
                    self.origin_mode,
                ));
            }
            b'8' => {
                self.pending_wrap = false;
                if let Some((row, col, attrs, origin)) = self.saved {
                    self.cursor.row = row.min(self.rows - 1);
                    self.cursor.col = col.min(self.cols - 1);
                    self.attrs = attrs;
                    self.origin_mode = origin;
                }
            }
            b'D' => self.linefeed(),
            b'E' => {
                self.pending_wrap = false;
                self.cursor.col = 0;
                self.linefeed();
            }
            b'M' => self.reverse_index(),
            b'c' => self.reset(),
            _ => {}
        }
        self.dirty = true;
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        if params.len() >= 2 && (params[0] == b"0" || params[0] == b"2") {
            let mut joined = Vec::new();
            for (idx, part) in params[1..].iter().enumerate() {
                if idx > 0 {
                    joined.push(b';');
                }
                joined.extend_from_slice(part);
            }
            if let Ok(title) = std::str::from_utf8(&joined) {
                let title = title.trim();
                if !title.is_empty() {
                    // OSC payloads are application-controlled; cap the stored
                    // title so an unbounded title cannot grow memory forever.
                    self.title = title.chars().take(MAX_TITLE_LEN).collect();
                }
            }
        }
    }
}

/// Approximate display width of a character (0, 1, or 2 cells).
pub fn char_width(ch: char) -> usize {
    let code = ch as u32;
    if code == 0 || code < 0x20 || (0x7f..=0x9f).contains(&code) {
        return 0;
    }
    if (0x0300..=0x036f).contains(&code)
        || (0x1160..=0x11ff).contains(&code)
        || (0x1ab0..=0x1aff).contains(&code)
        || (0x1dc0..=0x1dff).contains(&code)
        || (0x200b..=0x200f).contains(&code)
        || (0x202a..=0x202e).contains(&code)
        || (0x2060..=0x206f).contains(&code)
        || (0x20d0..=0x20ff).contains(&code)
        || (0xfe00..=0xfe0f).contains(&code)
        || (0xfe20..=0xfe2f).contains(&code)
        || (0xe0100..=0xe01ef).contains(&code)
    {
        return 0;
    }
    let wide = (0x1100..=0x115f).contains(&code)
        || (0x2329..=0x232a).contains(&code)
        || (0x2e80..=0xa4cf).contains(&code)
        || (0xac00..=0xd7a3).contains(&code)
        || (0xf900..=0xfaff).contains(&code)
        || (0xfe30..=0xfe4f).contains(&code)
        || (0xff00..=0xff60).contains(&code)
        || (0xffe0..=0xffe6).contains(&code)
        || (0x1f000..=0x1faff).contains(&code)
        || (0x20000..=0x3fffd).contains(&code);
    if wide {
        2
    } else {
        1
    }
}

fn cell_is_trimmable(cell: &Cell, col: usize, row: &Row) -> bool {
    if cell.ch != ' ' || cell.wide_tail {
        return false;
    }
    if cell.attrs.bg != Color::Default
        || cell.attrs.inverse
        || cell.attrs.underline
        || cell.attrs.strike
    {
        return false;
    }
    if row.combining.iter().any(|&(c, _)| c == col) {
        return false;
    }
    true
}

fn render_row(row: &Row, cursor_col: Option<usize>) -> RenderedLine {
    let mut runs: RenderedLine = Vec::new();
    let mut current: Option<Run> = None;

    // Resolve cursor cell (if cursor sits on wide_tail, highlight its lead cell).
    let active_cursor = cursor_col.map(|c| {
        let c = c.min(row.cells.len().saturating_sub(1));
        if c > 0 && row.cells[c].wide_tail {
            c - 1
        } else {
            c
        }
    });

    let mut trailing = row.cells.len();
    while trailing > 0 {
        let idx = trailing - 1;
        if active_cursor == Some(idx) || !cell_is_trimmable(&row.cells[idx], idx, row) {
            break;
        }
        trailing -= 1;
    }
    if let Some(cur) = active_cursor {
        if cur + 1 > trailing && cur < row.cells.len() {
            trailing = cur + 1;
        }
    }

    for (col, cell) in row.cells[..trailing].iter().enumerate() {
        if cell.wide_tail {
            continue;
        }
        let mut attrs = cell.attrs;
        if active_cursor == Some(col) {
            attrs.inverse = !attrs.inverse;
        }

        let push_into_run = |run: &mut Run, col_idx: usize, base: char| {
            run.text.push(base);
            for &(mc, mch) in &row.combining {
                if mc == col_idx {
                    run.text.push(mch);
                }
            }
        };

        match &mut current {
            Some(run) if run.attrs == attrs => {
                push_into_run(run, col, cell.ch);
            }
            Some(run) => {
                let mut next = Run {
                    text: String::new(),
                    attrs,
                };
                push_into_run(&mut next, col, cell.ch);
                runs.push(std::mem::replace(run, next));
            }
            None => {
                let mut next = Run {
                    text: String::new(),
                    attrs,
                };
                push_into_run(&mut next, col, cell.ch);
                current = Some(next);
            }
        }
    }
    if let Some(run) = current {
        runs.push(run);
    }
    runs
}

/// Map a 256-colour index to an RGB triple for rendering.
pub fn indexed_color(index: u8) -> (u8, u8, u8) {
    const BASE: [(u8, u8, u8); 16] = [
        (0x1c, 0x1f, 0x24),
        (0xd7, 0x5f, 0x61),
        (0x6f, 0xbf, 0x77),
        (0xd8, 0xb0, 0x5f),
        (0x6f, 0x9c, 0xf5),
        (0xb4, 0x88, 0xd8),
        (0x64, 0xc9, 0xc0),
        (0xd6, 0xde, 0xd6),
        (0x55, 0x60, 0x60),
        (0xff, 0x82, 0x7d),
        (0x8f, 0xe0, 0x94),
        (0xf2, 0xc1, 0x4e),
        (0x7a, 0xa7, 0xff),
        (0xd7, 0xa8, 0xf5),
        (0x8c, 0xe9, 0xdf),
        (0xf1, 0xf7, 0xf1),
    ];
    if index < 16 {
        return BASE[index as usize];
    }
    if index < 232 {
        let value = index - 16;
        let r = value / 36;
        let g = (value % 36) / 6;
        let b = value % 6;
        let scale = |v: u8| -> u8 {
            if v == 0 {
                0
            } else {
                55 + v * 40
            }
        };
        return (scale(r), scale(g), scale(b));
    }
    let grey = 8 + (index - 232) * 10;
    (grey, grey, grey)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_text_and_advances_cursor() {
        let mut term = Terminal::new(20, 4);
        term.feed(b"hello");
        assert_eq!(term.cursor().col, 5);
        let rendered = term.render();
        assert_eq!(rendered[0].first().unwrap().text, "hello");
    }

    #[test]
    fn carriage_return_and_linefeed() {
        let mut term = Terminal::new(10, 3);
        term.feed(b"abc\r\ndef");
        let rendered = term.render();
        assert_eq!(rendered[1][0].text, "def");
        assert_eq!(term.cursor().row, 1);
    }

    #[test]
    fn sgr_sets_colours() {
        let mut term = Terminal::new(10, 2);
        term.feed(b"\x1b[31;44mX\x1b[0mY");
        let line = &term.render()[0];
        assert_eq!(line[0].attrs.fg, Color::Indexed(1));
        assert_eq!(line[0].attrs.bg, Color::Indexed(4));
        assert_eq!(line[1].attrs.fg, Color::Default);
    }

    #[test]
    fn truecolor_is_parsed() {
        let mut term = Terminal::new(10, 2);
        term.feed(b"\x1b[38;2;10;20;30mZ");
        assert_eq!(term.render()[0][0].attrs.fg, Color::Rgb(10, 20, 30));
    }

    #[test]
    fn colon_form_sgr_is_parsed_without_flattening() {
        let mut term = Terminal::new(10, 2);
        term.feed(b"\x1b[38:2::255:0:0mX");
        assert_eq!(term.render()[0][0].attrs.fg, Color::Rgb(255, 0, 0));
        term.feed(b"\x1b[38:5:196mY");
        assert_eq!(term.render()[0][1].attrs.fg, Color::Indexed(196));
        term.feed(b"\x1b[1;4:0mZ");
        let attrs = term.render()[0][2].attrs;
        assert!(attrs.bold);
        assert!(!attrs.underline);
        term.feed(b"\x1b[4:3mW");
        assert!(term.render()[0][3].attrs.underline);
    }

    #[test]
    fn erase_display_clears_screen() {
        let mut term = Terminal::new(10, 3);
        term.feed(b"one\r\ntwo\x1b[2J");
        let rendered = term.render();
        assert!(rendered.iter().all(|line| line.is_empty()));
    }

    #[test]
    fn cursor_position_is_one_based() {
        let mut term = Terminal::new(10, 5);
        term.feed(b"\x1b[3;4HX");
        let rendered = term.render();
        assert_eq!(rendered[2][0].text, "   X");
        assert_eq!(term.cursor().col, 4);
    }

    #[test]
    fn scrolling_pushes_scrollback() {
        let mut term = Terminal::new(10, 3);
        term.feed(b"a\r\nb\r\nc\r\nd");
        assert_eq!(term.scrollback_len(), 1);
        assert_eq!(term.render()[0][0].text, "a");
    }

    #[test]
    fn alt_screen_is_restored() {
        let mut term = Terminal::new(10, 3);
        term.feed(b"main");
        term.feed(b"\x1b[?1049h");
        assert!(term.is_alt_screen());
        term.feed(b"alt");
        term.feed(b"\x1b[?1049l");
        assert!(!term.is_alt_screen());
        assert_eq!(term.render()[0][0].text, "main");
    }

    #[test]
    fn title_is_captured() {
        let mut term = Terminal::new(10, 2);
        term.feed(b"\x1b]2;mark@linux: ~\x07");
        assert_eq!(term.title(), "mark@linux: ~");
    }

    #[test]
    fn resize_preserves_content() {
        let mut term = Terminal::new(6, 2);
        term.feed(b"keep");
        term.resize(10, 4);
        assert_eq!(term.render()[0][0].text, "keep");
        assert_eq!(term.cols(), 10);
        assert_eq!(term.rows(), 4);
    }

    #[test]
    fn wide_characters_occupy_two_cells() {
        assert_eq!(char_width('한'), 2);
        assert_eq!(char_width('a'), 1);
        assert_eq!(char_width('\u{0301}'), 0);
    }

    #[test]
    fn insert_char_at_wide_tail_does_not_leave_orphan_cell() {
        let mut term = Terminal::new(6, 1);
        term.feed("한x".as_bytes());
        // Cursor on the trailing half of the wide character, then ICH 1.
        term.feed(b"\x1b[1;2H\x1b[1@");
        let row = &term.grid[0];
        for (i, cell) in row.cells.iter().enumerate() {
            if cell.wide_tail {
                assert!(i > 0, "orphan wide tail at column {i}");
                assert_eq!(
                    char_width(row.cells[i - 1].ch),
                    2,
                    "wide tail at column {i} has no wide lead"
                );
                assert!(!row.cells[i - 1].wide_tail);
            }
            if !cell.wide_tail && char_width(cell.ch) == 2 {
                assert!(
                    i + 1 < row.cells.len() && row.cells[i + 1].wide_tail,
                    "wide lead at column {i} has no trailing cell"
                );
            }
        }
    }

    #[test]
    fn insert_char_at_right_edge_does_not_orphan_wide_lead() {
        let mut term = Terminal::new(6, 1);
        term.feed("abcd한".as_bytes());
        term.feed(b"\x1b[1;1H\x1b[1@");
        let row = &term.grid[0];
        for (i, cell) in row.cells.iter().enumerate() {
            if cell.wide_tail {
                assert!(i > 0, "orphan wide tail at column {i}");
                assert_eq!(char_width(row.cells[i - 1].ch), 2);
                assert!(!row.cells[i - 1].wide_tail);
            }
            if !cell.wide_tail && char_width(cell.ch) == 2 {
                assert!(
                    i + 1 < row.cells.len() && row.cells[i + 1].wide_tail,
                    "wide lead at column {i} has no trailing cell"
                );
            }
        }
    }

    #[test]
    fn indexed_palette_extends_cube() {
        assert_eq!(indexed_color(16), (0, 0, 0));
        assert_eq!(indexed_color(231), (255, 255, 255));
        assert_eq!(indexed_color(232), (8, 8, 8));
    }

    #[test]
    fn csi_200_201_sequences_do_not_corrupt_screen() {
        let mut term = Terminal::new(10, 3);
        term.feed(b"\x1b[200~pasted\x1b[201~");
        let rendered = term.render();
        let text = rendered[0]
            .first()
            .map(|r| r.text.clone())
            .unwrap_or_default();
        assert_eq!(text, "pasted");
    }

    #[test]
    fn bracketed_paste_active_toggle() {
        let mut term = Terminal::new(10, 2);
        assert!(!term.is_bracketed_paste_active());
        term.feed(b"\x1b[?2004h");
        assert!(term.is_bracketed_paste_active());
        term.feed(b"\x1b[?2004l");
        assert!(!term.is_bracketed_paste_active());
    }

    #[test]
    fn erase_saved_lines_keeps_visible_screen() {
        let mut term = Terminal::new(10, 2);
        term.feed(b"one\r\ntwo\r\nthree");
        assert_eq!(term.scrollback_len(), 1);
        term.feed(b"\x1b[3J");
        assert_eq!(term.scrollback_len(), 0);
        let rendered = term.render();
        assert_eq!(rendered[0][0].text, "two");
        assert_eq!(rendered[1][0].text, "three");
    }

    #[test]
    fn alt_screen_47_starts_blank_and_restores_primary() {
        let mut term = Terminal::new(10, 3);
        term.feed(b"primary");
        term.feed(b"\x1b[?47h");
        assert!(term.is_alt_screen());
        let alt_text: String = term
            .render()
            .into_iter()
            .flat_map(|line| line.into_iter().map(|run| run.text))
            .collect();
        assert!(
            !alt_text.contains("primary"),
            "DECSET 47 must not display primary-screen contents"
        );
        term.feed(b"\x1b[?47l");
        assert_eq!(term.render()[0][0].text, "primary");
    }

    #[test]
    fn device_attributes_reply_and_modify_other_keys_is_ignored() {
        let mut term = Terminal::new(10, 2);
        // xterm modifyOtherKeys must not be parsed as SGR underline+dim.
        term.feed(b"\x1b[>4;2mX");
        assert_eq!(term.render()[0][0].attrs, Attrs::default());
        assert!(term.take_responses().is_empty());

        term.feed(b"\x1b[c");
        assert_eq!(term.take_responses(), vec![b"\x1b[?1;2c".to_vec()]);
        term.feed(b"\x1b[>c");
        assert_eq!(term.take_responses(), vec![b"\x1b[>0;1;0c".to_vec()]);
    }

    #[test]
    fn osc_title_is_length_capped() {
        let mut term = Terminal::new(10, 2);
        let long_title = "T".repeat(MAX_TITLE_LEN + 100);
        term.feed(format!("\x1b]2;{long_title}\x07").as_bytes());
        assert_eq!(term.title().chars().count(), MAX_TITLE_LEN);
    }

    #[test]
    fn dsr_cursor_position_report_is_queued() {
        let mut term = Terminal::new(10, 5);
        term.feed(b"\x1b[3;7H\x1b[6n\x1b[5n");
        let resps = term.take_responses();
        assert_eq!(resps, vec![b"\x1b[3;7R".to_vec(), b"\x1b[0n".to_vec()]);
        assert!(term.take_responses().is_empty());
    }

    #[test]
    fn response_queue_is_bounded() {
        let mut term = Terminal::new(10, 2);
        for _ in 0..(MAX_PENDING_RESPONSES * 4) {
            term.feed(b"\x1b[6n");
        }
        assert_eq!(term.take_responses().len(), MAX_PENDING_RESPONSES);
        // Draining the queue restores capacity.
        term.feed(b"\x1b[6n");
        assert_eq!(term.take_responses(), vec![b"\x1b[1;1R".to_vec()]);
    }

    #[test]
    fn origin_mode_affects_cpr_and_vpa() {
        let mut term = Terminal::new(10, 10);
        term.feed(b"\x1b[3;8r");
        term.feed(b"\x1b[?6h");
        // DECOM moves the cursor to the region top; CPR reports row 1.
        term.feed(b"\x1b[6n");
        assert_eq!(term.take_responses(), vec![b"\x1b[1;1R".to_vec()]);
        // VPA 2 selects the second row inside the region (absolute row 3).
        term.feed(b"\x1b[2d");
        assert_eq!(term.cursor().row, 3);
        term.feed(b"\x1b[6n");
        assert_eq!(term.take_responses(), vec![b"\x1b[2;1R".to_vec()]);
        // VPA past the region bottom clamps to the bottom.
        term.feed(b"\x1b[99d");
        assert_eq!(term.cursor().row, 7);
        term.feed(b"\x1b[?6l");
        term.feed(b"\x1b[2d");
        assert_eq!(term.cursor().row, 1);
    }

    #[test]
    fn grid_render_highlights_visible_cursor() {
        let mut term = Terminal::new(10, 2);
        term.feed(b"ab");
        let lines = term.render_grid_with_cursor();
        assert_eq!(lines[0].len(), 2);
        assert_eq!(lines[0][0].text, "ab");
        assert!(!lines[0][0].attrs.inverse);
        assert_eq!(lines[0][1].text, " ");
        assert!(lines[0][1].attrs.inverse);

        term.feed(b"\x1b[?25l");
        let hidden = term.render_grid_with_cursor();
        assert_eq!(hidden[0].len(), 1);
        assert!(!hidden[0][0].attrs.inverse);
    }
}
