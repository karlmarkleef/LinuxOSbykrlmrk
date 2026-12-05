//! LEOS Terminal — a real PTY-backed GTK4 terminal with tabs.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::{
    AlertDialog, Application, ApplicationWindow, Box as GtkBox, CssProvider, EventControllerKey,
    HeaderBar, Label, Notebook, Orientation, ScrolledWindow, TextBuffer, TextMark, TextTag,
    TextView,
};
use leos_design::tokens::{palette, Palette, ThemeMode};
use leos_terminal::pty::Pty;
use leos_terminal::screen::{indexed_color, Attrs, Color, RenderedLine, Terminal};
use leos_terminal::{
    parse_font_size, sanitize_bracketed_paste, APP_ID, APP_NAME, DEFAULT_SHELL, MAX_FONT_SIZE,
    MIN_FONT_SIZE,
};

/// Cap on dynamically generated truecolor tags per buffer to prevent unbounded growth.
const MAX_BUFFER_TAGS: i32 = 2048;
/// Shared fallback tag used once [`MAX_BUFFER_TAGS`] is reached.
const OVERFLOW_TAG: &str = "leos-overflow";

fn config_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/leos/terminal.conf")
}

fn load_font_size() -> i32 {
    std::fs::read_to_string(config_path())
        .map(|text| parse_font_size(&text))
        .unwrap_or_else(|_| parse_font_size(""))
}

fn save_font_size(size: i32) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, format!("# LEOS Terminal\nfont_size={size}\n"));
}

fn shell_path() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_SHELL.to_owned())
}

fn theme_palette() -> Palette {
    palette(ThemeMode::Dark, leos_design::theme::load().accent).colors
}

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim_start_matches('#');
    // `s[0..2]` byte slicing panics if the string is not ASCII; theme/config
    // values are user-controlled, so validate before slicing.
    if s.len() < 6 || !s.is_ascii() {
        return (0, 0, 0);
    }
    let parse =
        |range: std::ops::Range<usize>| -> u8 { u8::from_str_radix(&s[range], 16).unwrap_or(0) };
    (parse(0..2), parse(2..4), parse(4..6))
}

fn color_rgb(color: Color, fallback: &str) -> (u8, u8, u8) {
    match color {
        Color::Default => parse_hex_rgb(fallback),
        Color::Indexed(index) => indexed_color(index),
        Color::Rgb(r, g, b) => (r, g, b),
    }
}

fn format_rgb((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Blend `fg` toward `bg` for SGR dim (`CSI 2 m`) rendering.
fn dim_rgb(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> (u8, u8, u8) {
    let blend = |f: u8, b: u8| -> u8 { ((u16::from(f) * 55 + u16::from(b) * 45) / 100) as u8 };
    (blend(fg.0, bg.0), blend(fg.1, bg.1), blend(fg.2, bg.2))
}

/// Compute the GTK tag name for a rendition.
fn tag_name(attrs: &Attrs) -> String {
    format!(
        "leos-{:?}-{:?}-{}-{}-{}-{}-{}-{}",
        attrs.fg,
        attrs.bg,
        attrs.bold,
        attrs.dim,
        attrs.italic,
        attrs.underline,
        attrs.inverse,
        attrs.strike
    )
}

fn ensure_tag(buffer: &TextBuffer, attrs: &Attrs, colors: &Palette) -> TextTag {
    let table = buffer.tag_table();
    let name = tag_name(attrs);
    if let Some(tag) = table.lookup(&name) {
        return tag;
    }
    // `MAX_BUFFER_TAGS` is a hard limit. Quantizing colours alone did not
    // bound the table, because bold/italic/underline combinations (and mixed
    // foreground/background pairs) still produced unbounded distinct names.
    // Once the table is full, all new renditions share one fallback tag.
    if table.size() >= MAX_BUFFER_TAGS {
        if let Some(tag) = table.lookup(OVERFLOW_TAG) {
            return tag;
        }
        let tag = TextTag::builder().name(OVERFLOW_TAG).build();
        tag.set_foreground(Some(colors.text));
        tag.set_background(Some(colors.bg));
        table.add(&tag);
        return tag;
    }
    let fg_rgb = color_rgb(attrs.fg, colors.text);
    let bg_rgb = color_rgb(attrs.bg, colors.bg);
    let (fg_rgb, bg_rgb) = if attrs.inverse {
        (bg_rgb, fg_rgb)
    } else {
        (fg_rgb, bg_rgb)
    };
    let fg_rgb = if attrs.dim {
        dim_rgb(fg_rgb, bg_rgb)
    } else {
        fg_rgb
    };
    let foreground = format_rgb(fg_rgb);
    let background = format_rgb(bg_rgb);
    let tag = TextTag::builder().name(&name).build();
    tag.set_foreground(Some(&foreground));
    tag.set_background(Some(&background));
    if attrs.bold {
        tag.set_weight(700);
    }
    if attrs.italic {
        tag.set_style(gtk4::pango::Style::Italic);
    }
    if attrs.underline {
        tag.set_underline(gtk4::pango::Underline::Single);
    }
    if attrs.strike {
        tag.set_strikethrough(true);
    }
    table.add(&tag);
    tag
}

fn insert_rendered_lines(
    buffer: &TextBuffer,
    end: &mut gtk4::TextIter,
    lines: &[RenderedLine],
    colors: &Palette,
) {
    for line in lines {
        if line.is_empty() {
            buffer.insert(end, "\n");
            continue;
        }
        for run in line {
            let tag = ensure_tag(buffer, &run.attrs, colors);
            buffer.insert_with_tags(end, &run.text, &[&tag]);
        }
        buffer.insert(end, "\n");
    }
}

struct Tab {
    pty: Pty,
    terminal: Terminal,
    view: TextView,
    buffer: TextBuffer,
    end_mark: TextMark,
    label: Label,
    scroller: ScrolledWindow,
    cols: usize,
    rows: usize,
    colors: Palette,
    exit_noted: bool,
    exit_status: Option<std::process::ExitStatus>,
    last_title: String,
    last_scrolled: usize,
    last_buffer_sb_lines: usize,
    last_epoch: u64,
    last_view_size: (i32, i32, i32),
}

impl Tab {
    /// Incrementally render terminal output and cursor state into the GTK buffer.
    ///
    /// When the scrollback epoch matches and new scrollback fits cleanly as an
    /// append, only the newly scrolled-out lines and the visible grid are
    /// updated, leaving existing scrollback untouched so GTK never resets the
    /// viewport scroll position to 0.
    fn render(&mut self) {
        let adjustment = self.scroller.vadjustment();
        let max_scroll = (adjustment.upper() - adjustment.page_size()).max(0.0);
        let follow = max_scroll <= 1.0 || adjustment.value() >= max_scroll - 4.0;
        let scroll_pos = if follow {
            None
        } else {
            Some(adjustment.value())
        };

        let epoch = self.terminal.epoch();
        let scrolled = self.terminal.scrolled_out();
        let sb_len = self.terminal.scrollback_len();
        let delta = scrolled.saturating_sub(self.last_scrolled);
        let incremental =
            epoch == self.last_epoch && scrolled >= self.last_scrolled && delta <= sb_len;

        let grid = self.terminal.render_grid_with_cursor();

        if incremental {
            let mut grid_start = self
                .buffer
                .iter_at_line(self.last_buffer_sb_lines as i32)
                .unwrap_or_else(|| self.buffer.end_iter());
            let mut end = self.buffer.end_iter();
            self.buffer.delete(&mut grid_start, &mut end);

            if delta > 0 {
                let appended_sb = self
                    .terminal
                    .render_scrollback_range((sb_len - delta)..sb_len);
                let mut end = self.buffer.end_iter();
                insert_rendered_lines(&self.buffer, &mut end, &appended_sb, &self.colors);
            }
            let mut end = self.buffer.end_iter();
            insert_rendered_lines(&self.buffer, &mut end, &grid, &self.colors);

            let new_sb_total = self.last_buffer_sb_lines + delta;
            let limit = self.terminal.scrollback_limit();
            if new_sb_total > limit {
                let excess = new_sb_total - limit;
                let mut top = self.buffer.start_iter();
                let mut cut = self
                    .buffer
                    .iter_at_line(excess as i32)
                    .unwrap_or_else(|| self.buffer.end_iter());
                self.buffer.delete(&mut top, &mut cut);
                self.last_buffer_sb_lines = limit;
            } else {
                self.last_buffer_sb_lines = new_sb_total;
            }
        } else {
            let sb = self.terminal.render_scrollback_range(0..sb_len);
            self.buffer.set_text("");
            let mut end = self.buffer.end_iter();
            insert_rendered_lines(&self.buffer, &mut end, &sb, &self.colors);
            insert_rendered_lines(&self.buffer, &mut end, &grid, &self.colors);
            self.last_buffer_sb_lines = sb_len;
            self.last_epoch = epoch;
        }
        self.last_scrolled = scrolled;

        if follow {
            self.buffer
                .move_mark(&self.end_mark, &self.buffer.end_iter());
            self.view
                .scroll_to_mark(&self.end_mark, 0.0, false, 0.0, 1.0);
        } else if !incremental {
            if let Some(pos) = scroll_pos {
                let scroller_weak = self.scroller.downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(scroller) = scroller_weak.upgrade() {
                        let adj = scroller.vadjustment();
                        let max_val = (adj.upper() - adj.page_size()).max(0.0);
                        adj.set_value(pos.clamp(0.0, max_val));
                    }
                });
            }
        }
    }

    /// Drain PTY I/O, update terminal model, title, and process exit status.
    fn poll_pty(&mut self) {
        let _ = self.pty.flush_writes();

        let mut bytes = Vec::new();
        let _ = self.pty.read_available(&mut bytes);
        if !bytes.is_empty() {
            self.terminal.feed(&bytes);
        }

        for response in self.terminal.take_responses() {
            let _ = self.pty.queue_write(&response);
        }

        let title = self.terminal.title();
        if title != self.last_title {
            self.last_title = title.to_owned();
            self.label.set_label(&self.last_title);
        }

        // Reap the child on every poll, even before PTY EOF. A background
        // grandchild can keep the slave open after the shell exits; waiting for
        // EOF would leave the shell as a zombie for the life of the tab.
        if self.exit_status.is_none() {
            if let Ok(Some(status)) = self.pty.try_wait() {
                self.exit_status = Some(status);
            }
        }
        // Note the exit as soon as the shell is reaped. Waiting for PTY EOF
        // hides the notice forever when a background grandchild keeps the slave
        // open, leaving the tab looking frozen.
        if !self.exit_noted {
            if let Some(status) = self.exit_status {
                self.exit_noted = true;
                let message = match status.code() {
                    Some(code) => format!("\r\n[process exited with status {code}]\r\n"),
                    None => "\r\n[process exited]\r\n".to_owned(),
                };
                self.terminal.feed(message.as_bytes());
            }
        }
    }

    /// Recompute terminal geometry when view size or font changes, and render if dirty.
    fn update_geometry_and_render(&mut self, font_size: i32) {
        let width = self.view.width();
        let height = self.view.height();
        if width > 50 && height > 50 && (width, height, font_size) != self.last_view_size {
            self.last_view_size = (width, height, font_size);
            let layout = self.view.create_pango_layout(Some("MMMMMMMMMM"));
            let mut description = gtk4::pango::FontDescription::from_string("Noto Sans Mono");
            description.set_absolute_size(f64::from(font_size) * f64::from(gtk4::pango::SCALE));
            layout.set_font_description(Some(&description));
            let (px_w, px_h) = layout.pixel_size();
            let char_w = (px_w / 10).max(1);
            let char_h = px_h.max(1);
            let cols = ((width - 20) / char_w).max(2) as usize;
            let rows = ((height - 16) / char_h).max(2) as usize;
            if cols != self.cols || rows != self.rows {
                self.cols = cols;
                self.rows = rows;
                self.terminal.resize(cols, rows);
                let cols_u16 = u16::try_from(cols).unwrap_or(u16::MAX);
                let rows_u16 = u16::try_from(rows).unwrap_or(u16::MAX);
                let _ = self.pty.resize(cols_u16, rows_u16);
            }
        }
        if self.terminal.take_dirty() {
            self.render();
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        // The shell is gone; any process still holding the slave is a
        // background job and must not receive the user's keystrokes.
        if self.exit_status.is_some() {
            return;
        }
        let _ = self.pty.queue_write(bytes);
    }

    /// Gracefully shut down this tab's PTY and every process in its session.
    ///
    /// This must run even when the shell itself has already exited: a
    /// background job can still hold the PTY open and would otherwise survive
    /// until the `Pty` is dropped.
    fn shutdown(&mut self) -> bool {
        self.pty.terminate()
    }
}

fn csi_modifier(shift: bool, alt: bool, ctrl: bool) -> u8 {
    1 + u8::from(shift) + u8::from(alt) * 2 + u8::from(ctrl) * 4
}

fn encode_modified_csi_letter(letter: char, mod_code: u8) -> Vec<u8> {
    if mod_code == 1 {
        format!("\x1b[{letter}").into_bytes()
    } else {
        format!("\x1b[1;{mod_code}{letter}").into_bytes()
    }
}

fn encode_modified_tilde(code: u8, mod_code: u8) -> Vec<u8> {
    if mod_code == 1 {
        format!("\x1b[{code}~").into_bytes()
    } else {
        format!("\x1b[{code};{mod_code}~").into_bytes()
    }
}

fn key_bytes(keyval: gtk4::gdk::Key, state: gtk4::gdk::ModifierType) -> Option<Vec<u8>> {
    use gtk4::gdk::Key;
    let ctrl = state.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
    let shift = state.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
    let alt = state.contains(gtk4::gdk::ModifierType::ALT_MASK);
    let mod_code = csi_modifier(shift, alt, ctrl);

    // Let Notebook handle Ctrl+PageUp / Ctrl+PageDown tab switching.
    if ctrl && matches!(keyval, Key::Page_Up | Key::Page_Down) {
        return None;
    }

    let simple_special = match keyval {
        Key::Return | Key::KP_Enter => Some(vec![b'\r']),
        Key::BackSpace => Some(vec![0x7f]),
        Key::Tab => Some(vec![b'\t']),
        Key::ISO_Left_Tab => Some(b"\x1b[Z".to_vec()),
        Key::Escape => Some(vec![0x1b]),
        _ => None,
    };
    if let Some(mut bytes) = simple_special {
        if alt && keyval != Key::Escape && keyval != Key::ISO_Left_Tab {
            bytes.insert(0, 0x1b);
        }
        return Some(bytes);
    }

    let nav_bytes = match keyval {
        Key::Up => Some(encode_modified_csi_letter('A', mod_code)),
        Key::Down => Some(encode_modified_csi_letter('B', mod_code)),
        Key::Right => Some(encode_modified_csi_letter('C', mod_code)),
        Key::Left => Some(encode_modified_csi_letter('D', mod_code)),
        Key::Home => Some(encode_modified_csi_letter('H', mod_code)),
        Key::End => Some(encode_modified_csi_letter('F', mod_code)),
        Key::Insert => Some(encode_modified_tilde(2, mod_code)),
        Key::Delete => Some(encode_modified_tilde(3, mod_code)),
        Key::Page_Up => Some(encode_modified_tilde(5, mod_code)),
        Key::Page_Down => Some(encode_modified_tilde(6, mod_code)),
        Key::F1 | Key::F2 | Key::F3 | Key::F4 => {
            let letter = match keyval {
                Key::F1 => 'P',
                Key::F2 => 'Q',
                Key::F3 => 'R',
                _ => 'S',
            };
            if mod_code == 1 {
                Some(format!("\x1bO{letter}").into_bytes())
            } else {
                Some(format!("\x1b[1;{mod_code}{letter}").into_bytes())
            }
        }
        Key::F5 => Some(encode_modified_tilde(15, mod_code)),
        Key::F6 => Some(encode_modified_tilde(17, mod_code)),
        Key::F7 => Some(encode_modified_tilde(18, mod_code)),
        Key::F8 => Some(encode_modified_tilde(19, mod_code)),
        Key::F9 => Some(encode_modified_tilde(20, mod_code)),
        Key::F10 => Some(encode_modified_tilde(21, mod_code)),
        Key::F11 => Some(encode_modified_tilde(23, mod_code)),
        Key::F12 => Some(encode_modified_tilde(24, mod_code)),
        _ => None,
    };
    if let Some(bytes) = nav_bytes {
        return Some(bytes);
    }

    let mut bytes = Vec::new();
    if ctrl {
        let character = keyval.to_unicode()?;
        let lower = character.to_ascii_lowercase();
        if lower.is_ascii_alphabetic() {
            bytes.push((lower as u8) & 0x1f);
        } else {
            match character {
                ' ' | '@' | '2' => bytes.push(0x00),
                '[' | '3' => bytes.push(0x1b),
                '\\' | '4' => bytes.push(0x1c),
                ']' | '5' => bytes.push(0x1d),
                '^' | '6' | '~' => bytes.push(0x1e),
                '_' | '7' | '-' | '/' => bytes.push(0x1f),
                '?' | '8' => bytes.push(0x7f),
                '0' | '1' | '9' => bytes.push(character as u8),
                _ => return None,
            }
        }
    } else {
        let character = keyval.to_unicode()?;
        let mut buffer = [0u8; 4];
        bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
    }
    if alt {
        bytes.insert(0, 0x1b);
    }
    Some(bytes)
}

fn copy_selection(view: &TextView) {
    let buffer = view.buffer();
    if let Some((start, end)) = buffer.selection_bounds() {
        let text = buffer.text(&start, &end, true);
        if let Some(display) = gtk4::gdk::Display::default() {
            display.clipboard().set_text(&text);
        }
    }
}

fn paste_into(tab_weak: Weak<RefCell<Tab>>) {
    let Some(display) = gtk4::gdk::Display::default() else {
        return;
    };
    let clipboard = display.clipboard();
    clipboard.read_text_async(gtk4::gio::Cancellable::NONE, move |result| match result {
        Ok(Some(text)) => {
            let Some(tab) = tab_weak.upgrade() else {
                return;
            };
            let mut tab_mut = tab.borrow_mut();
            if tab_mut.pty.is_eof() {
                return;
            }
            if tab_mut.terminal.is_bracketed_paste_active() {
                let clean = sanitize_bracketed_paste(&text);
                let mut payload = Vec::with_capacity(clean.len() + 12);
                payload.extend_from_slice(b"\x1b[200~");
                payload.extend_from_slice(clean.as_bytes());
                payload.extend_from_slice(b"\x1b[201~");
                tab_mut.send(&payload);
            } else {
                tab_mut.send(text.as_bytes());
            }
        }
        Ok(None) => {}
        Err(err) => {
            eprintln!("LEOS Terminal: failed to read clipboard for paste: {err}");
        }
    });
}

fn build_tab() -> Result<Rc<RefCell<Tab>>, Box<dyn std::error::Error>> {
    let shell = shell_path();
    let pty = Pty::spawn(&shell, 80, 24)?;
    let terminal = Terminal::new(80, 24);
    let view = TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::None)
        .left_margin(10)
        .right_margin(10)
        .top_margin(8)
        .bottom_margin(8)
        .build();
    view.add_css_class("leos-terminal");
    let buffer = view.buffer();
    let end_mark = buffer.create_mark(Some("leos-end"), &buffer.end_iter(), false);
    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&view)
        .build();
    scroller.add_css_class("leos-scroll");
    let label = Label::new(Some("Terminal"));

    let tab = Rc::new(RefCell::new(Tab {
        pty,
        terminal,
        view: view.clone(),
        buffer,
        end_mark,
        label,
        scroller,
        cols: 80,
        rows: 24,
        colors: theme_palette(),
        exit_noted: false,
        exit_status: None,
        last_title: "Terminal".to_owned(),
        last_scrolled: 0,
        last_buffer_sb_lines: 0,
        last_epoch: 0,
        last_view_size: (0, 0, 0),
    }));

    let controller = EventControllerKey::new();
    let key_tab = Rc::downgrade(&tab);
    controller.connect_key_pressed(move |_, keyval, _keycode, state| {
        let Some(tab_rc) = key_tab.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let ctrl = state.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
        if ctrl && shift {
            match keyval {
                gtk4::gdk::Key::c | gtk4::gdk::Key::C => {
                    let view = tab_rc.borrow().view.clone();
                    copy_selection(&view);
                    return glib::Propagation::Stop;
                }
                gtk4::gdk::Key::v | gtk4::gdk::Key::V => {
                    paste_into(Rc::downgrade(&tab_rc));
                    return glib::Propagation::Stop;
                }
                // Window-level shortcuts must see these combinations.
                gtk4::gdk::Key::t
                | gtk4::gdk::Key::T
                | gtk4::gdk::Key::w
                | gtk4::gdk::Key::W
                | gtk4::gdk::Key::equal
                | gtk4::gdk::Key::plus
                | gtk4::gdk::Key::minus
                | gtk4::gdk::Key::underscore
                | gtk4::gdk::Key::KP_Add
                | gtk4::gdk::Key::KP_Subtract => return glib::Propagation::Proceed,
                _ => {}
            }
        }
        if let Some(bytes) = key_bytes(keyval, state) {
            tab_rc.borrow_mut().send(&bytes);
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    view.add_controller(controller);

    let click = gtk4::GestureClick::new();
    let click_tab = Rc::downgrade(&tab);
    click.connect_pressed(move |_, _, _, _| {
        if let Some(tab_rc) = click_tab.upgrade() {
            tab_rc.borrow().view.grab_focus();
        }
    });
    view.add_controller(click);

    Ok(tab)
}

fn install_terminal_css(font_size: i32) {
    thread_local! {
        static PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
        static ADDED: RefCell<bool> = const { RefCell::new(false) };
    }
    let colors = theme_palette();
    PROVIDER.with(|slot| {
        let mut slot = slot.borrow_mut();
        let provider = slot.get_or_insert_with(CssProvider::new);
        provider.load_from_data(&format!(
            "textview.leos-terminal {{ font-family: \"Noto Sans Mono\", monospace; font-size: {font_size}px; background-color: {}; color: {}; }}\n\
             textview.leos-terminal text {{ background-color: {}; color: {}; }}\n\
             textview.leos-terminal selection {{ background-color: {}cc; color: {}; }}",
            colors.bg, colors.text, colors.bg, colors.text, colors.accent, colors.text
        ));
        if !ADDED.with(|a| *a.borrow()) {
            ADDED.with(|a| *a.borrow_mut() = true);
            if let Some(display) = gtk4::gdk::Display::default() {
                gtk4::style_context_add_provider_for_display(
                    &display,
                    provider,
                    gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            }
        }
    });
}

fn show_error_dialog(window: &ApplicationWindow, err: &dyn std::fmt::Display) {
    let dialog = AlertDialog::builder()
        .message("Terminal Error")
        .detail(format!("Failed to create terminal tab: {err}"))
        .modal(true)
        .buttons(["Close"])
        .cancel_button(0)
        .default_button(0)
        .build();
    dialog.choose(Some(window), None::<&gtk4::gio::Cancellable>, |_| {});
}

fn main() {
    let font_size = Rc::new(Cell::new(load_font_size()));
    let app = Application::builder().application_id(APP_ID).build();
    {
        let initial_font = font_size.get();
        app.connect_startup(move |_| {
            leos_design::theme::install();
            install_terminal_css(initial_font);
        });
    }
    app.connect_activate(move |app| build_ui(app, font_size.clone()));
    app.run();
}

fn build_ui(app: &Application, font_size: Rc<Cell<i32>>) {
    install_terminal_css(font_size.get());

    let window = ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .default_width(1100)
        .default_height(720)
        .build();
    window.add_css_class(leos_design::WINDOW_CLASS);

    let notebook = Notebook::new();
    notebook.set_scrollable(true);
    notebook.set_hexpand(true);
    notebook.set_vexpand(true);

    let tabs: Rc<RefCell<Vec<Rc<RefCell<Tab>>>>> = Rc::new(RefCell::new(Vec::new()));
    let closed = Rc::new(Cell::new(false));

    let header = HeaderBar::new();
    let new_button = gtk4::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text("New tab (Ctrl+Shift+T)")
        .build();
    new_button.add_css_class("flat");
    header.pack_start(&new_button);

    let zoom_box = GtkBox::new(Orientation::Horizontal, 2);
    let zoom_out = gtk4::Button::builder()
        .icon_name("zoom-out-symbolic")
        .tooltip_text("Smaller font")
        .build();
    zoom_out.add_css_class("flat");
    let zoom_in = gtk4::Button::builder()
        .icon_name("zoom-in-symbolic")
        .tooltip_text("Larger font")
        .build();
    zoom_in.add_css_class("flat");
    zoom_box.append(&zoom_out);
    zoom_box.append(&zoom_in);
    header.pack_end(&zoom_box);

    let shell_title = gtk4::Label::new(Some(APP_NAME));
    shell_title.add_css_class("title");
    header.set_title_widget(Some(&shell_title));

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.append(&header);
    root.append(&notebook);
    window.set_child(Some(&root));

    let add_tab = {
        let notebook_weak = notebook.downgrade();
        let tabs_weak = Rc::downgrade(&tabs);
        let window_weak = window.downgrade();
        Rc::new(move || {
            let (Some(notebook), Some(tabs), Some(window)) = (
                notebook_weak.upgrade(),
                tabs_weak.upgrade(),
                window_weak.upgrade(),
            ) else {
                return;
            };
            match build_tab() {
                Ok(tab) => {
                    let label = tab.borrow().label.clone();
                    let scroller = tab.borrow().scroller.clone();
                    let view = tab.borrow().view.clone();
                    notebook.append_page(&scroller, Some(&label));
                    notebook.set_tab_reorderable(&scroller, true);
                    tabs.borrow_mut().push(tab);
                    let page = notebook.page_num(&scroller).unwrap_or_default();
                    notebook.set_current_page(Some(page));
                    view.grab_focus();
                    window.set_title(Some(APP_NAME));
                }
                Err(e) => {
                    eprintln!("LEOS Terminal: failed to create tab: {e}");
                    show_error_dialog(&window, &e);
                }
            }
        })
    };
    add_tab();

    new_button.connect_clicked({
        let add_tab = add_tab.clone();
        move |_| add_tab()
    });

    let apply_font = {
        let font_size = font_size.clone();
        Rc::new(move |delta: i32| {
            let next = (font_size.get() + delta).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
            font_size.set(next);
            save_font_size(next);
            install_terminal_css(next);
        })
    };
    zoom_in.connect_clicked({
        let apply_font = apply_font.clone();
        move |_| apply_font(1)
    });
    zoom_out.connect_clicked({
        let apply_font = apply_font.clone();
        move |_| apply_font(-1)
    });

    // Keyboard shortcuts handled at the window level.
    let keys = EventControllerKey::new();
    let shortcut_tabs = Rc::downgrade(&tabs);
    let shortcut_notebook = notebook.downgrade();
    let shortcut_add = add_tab;
    let shortcut_font = apply_font;
    let shortcut_window = window.downgrade();
    keys.connect_key_pressed(move |_, keyval, _keycode, state| {
        let ctrl = state.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
        if ctrl && shift {
            match keyval {
                gtk4::gdk::Key::t | gtk4::gdk::Key::T => {
                    shortcut_add();
                    return glib::Propagation::Stop;
                }
                gtk4::gdk::Key::w | gtk4::gdk::Key::W => {
                    let (Some(tabs_rc), Some(notebook), Some(window)) = (
                        shortcut_tabs.upgrade(),
                        shortcut_notebook.upgrade(),
                        shortcut_window.upgrade(),
                    ) else {
                        return glib::Propagation::Proceed;
                    };
                    if let Some(page) = notebook.current_page() {
                        let target = notebook
                            .nth_page(Some(page))
                            .map(|widget| widget.as_ptr() as usize);
                        let (removed_tab, should_close) = {
                            let mut tabs = tabs_rc.borrow_mut();
                            let found = tabs
                                .iter()
                                .position(|t| Some(t.borrow().scroller.as_ptr() as usize) == target)
                                .map(|idx| tabs.remove(idx));
                            (found, tabs.is_empty())
                        };
                        if let Some(tab) = removed_tab {
                            tab.borrow_mut().shutdown();
                        }
                        notebook.remove_page(Some(page));
                        if should_close {
                            window.close();
                        }
                    }
                    return glib::Propagation::Stop;
                }
                gtk4::gdk::Key::equal | gtk4::gdk::Key::plus | gtk4::gdk::Key::KP_Add => {
                    shortcut_font(1);
                    return glib::Propagation::Stop;
                }
                gtk4::gdk::Key::minus
                | gtk4::gdk::Key::underscore
                | gtk4::gdk::Key::KP_Subtract => {
                    shortcut_font(-1);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);

    // Keep `tabs` order in sync when user drag-reorders notebook pages.
    let reorder_tabs = Rc::downgrade(&tabs);
    let reorder_notebook = notebook.downgrade();
    notebook.connect_page_reordered(move |_, _child, _page_num| {
        let (Some(tabs_rc), Some(notebook)) = (reorder_tabs.upgrade(), reorder_notebook.upgrade())
        else {
            return;
        };
        let mut tabs = tabs_rc.borrow_mut();
        let mut ordered: Vec<Rc<RefCell<Tab>>> = Vec::with_capacity(tabs.len());
        for i in 0..notebook.n_pages() {
            if let Some(w) = notebook.nth_page(Some(i)) {
                let ptr = w.as_ptr() as usize;
                if let Some(tab) = tabs
                    .iter()
                    .find(|t| t.borrow().scroller.as_ptr() as usize == ptr)
                {
                    ordered.push(tab.clone());
                }
            }
        }
        if ordered.len() == tabs.len() {
            *tabs = ordered;
        }
    });

    // Focus and render the newly selected tab immediately when switching pages.
    let switch_tabs = Rc::downgrade(&tabs);
    let switch_font = font_size.clone();
    notebook.connect_switch_page(move |_, page_widget, _| {
        let Some(tabs_rc) = switch_tabs.upgrade() else {
            return;
        };
        let target = page_widget.as_ptr() as usize;
        let found = tabs_rc
            .borrow()
            .iter()
            .find(|t| t.borrow().scroller.as_ptr() as usize == target)
            .cloned();
        if let Some(tab) = found {
            let view = tab.borrow().view.clone();
            let current_font = switch_font.get();
            let tab_weak = Rc::downgrade(&tab);
            glib::idle_add_local_once(move || {
                if let Some(tab_rc) = tab_weak.upgrade() {
                    tab_rc.borrow_mut().update_geometry_and_render(current_font);
                }
                view.grab_focus();
            });
        }
    });

    // Cleanly terminate all tab PTYs and stop the poll timer on window close.
    {
        let close_tabs = Rc::downgrade(&tabs);
        let close_flag = closed.clone();
        window.connect_close_request(move |_| {
            close_flag.set(true);
            if let Some(tabs_rc) = close_tabs.upgrade() {
                let drained: Vec<Rc<RefCell<Tab>>> = tabs_rc.borrow_mut().drain(..).collect();
                for tab in drained {
                    tab.borrow_mut().shutdown();
                }
            }
            glib::Propagation::Proceed
        });
    }

    // The timer is the tab registry's owner for the lifetime of the UI. Every
    // event handler captures a `Weak` reference to avoid cycles, so without one
    // strong owner the `Vec` (and every `Tab`/`Pty` in it) would be dropped as
    // soon as `build_ui` returns, killing the shell immediately after startup.
    let timer_tabs = tabs.clone();
    let timer_font = font_size;
    let timer_notebook = notebook.downgrade();
    let timer_closed = closed;
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        if timer_closed.get() {
            return glib::ControlFlow::Break;
        }
        let Some(notebook) = timer_notebook.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let current = timer_font.get();
        let active_ptr = notebook
            .current_page()
            .and_then(|page| notebook.nth_page(Some(page)))
            .map(|widget| widget.as_ptr() as usize);

        // Snapshot tab handles before borrowing individual tabs to avoid holding
        // the registry borrow across widget updates.
        let snapshot: Vec<Rc<RefCell<Tab>>> = timer_tabs.borrow().clone();
        for tab in snapshot {
            let is_active = Some(tab.borrow().scroller.as_ptr() as usize) == active_ptr;
            let mut tab_mut = tab.borrow_mut();
            tab_mut.poll_pty();
            if is_active {
                tab_mut.update_geometry_and_render(current);
            }
        }
        glib::ControlFlow::Continue
    });

    window.present();
    let first_tab = tabs.borrow().first().cloned();
    if let Some(tab) = first_tab {
        tab.borrow().view.grab_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk4::gdk::{Key, ModifierType};

    #[test]
    fn alt_prefix_preserved_on_special_keys() {
        assert_eq!(
            key_bytes(Key::BackSpace, ModifierType::ALT_MASK),
            Some(vec![0x1b, 0x7f])
        );
        assert_eq!(
            key_bytes(Key::Return, ModifierType::ALT_MASK),
            Some(vec![0x1b, b'\r'])
        );
    }

    #[test]
    fn navigation_keys_encode_xterm_modifiers() {
        assert_eq!(
            key_bytes(Key::Left, ModifierType::CONTROL_MASK),
            Some(b"\x1b[1;5D".to_vec())
        );
        assert_eq!(
            key_bytes(Key::Right, ModifierType::ALT_MASK),
            Some(b"\x1b[1;3C".to_vec())
        );
    }

    #[test]
    fn ctrl_page_keys_yield_to_notebook() {
        assert_eq!(key_bytes(Key::Page_Up, ModifierType::CONTROL_MASK), None);
        assert_eq!(key_bytes(Key::Page_Down, ModifierType::CONTROL_MASK), None);
    }

    #[test]
    fn ctrl_symbols_produce_control_codes() {
        assert_eq!(
            key_bytes(Key::backslash, ModifierType::CONTROL_MASK),
            Some(vec![0x1c])
        );
        assert_eq!(
            key_bytes(Key::bracketleft, ModifierType::CONTROL_MASK),
            Some(vec![0x1b])
        );
        assert_eq!(
            key_bytes(Key::bracketright, ModifierType::CONTROL_MASK),
            Some(vec![0x1d])
        );
    }

    #[test]
    fn parse_hex_rgb_rejects_non_ascii_without_panicking() {
        assert_eq!(parse_hex_rgb("éééé"), (0, 0, 0));
        assert_eq!(parse_hex_rgb("#zzzzzz"), (0, 0, 0));
        assert_eq!(parse_hex_rgb("#1c1f24"), (0x1c, 0x1f, 0x24));
    }

    #[test]
    fn vietnamese_unicode_encodes_as_utf8() {
        use glib::translate::FromGlib;
        // GDK Unicode keysyms are 0x01000000 + codepoint. Building the value
        // directly avoids depending on the host keymap naming the keysym.
        let key = unsafe { Key::from_glib(0x0100_0000 | u32::from('ệ')) };
        assert_eq!(
            key_bytes(key, ModifierType::empty()),
            Some("ệ".as_bytes().to_vec())
        );
    }
}
