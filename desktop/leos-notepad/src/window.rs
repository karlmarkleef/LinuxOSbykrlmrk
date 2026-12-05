//! Notepad window implementation (simple GTK4 application)

use glib;
use gtk4::gio;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box, Button, Entry, FileDialog, FileFilter, HeaderBar, Label,
    Notebook, Orientation, Revealer, ScrolledWindow, SearchEntry, Separator, Stack, TextBuffer,
    TextIter, TextView,
};
use sourceview5::prelude::*;
use sourceview5::{Buffer, LanguageManager, SmartHomeEndType, View};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use crate::document::Document;

#[derive(Default)]
struct NotepadWindowInner {
    notebook: Option<Notebook>,
    tab_stack: Option<Stack>,
    find_panel: Option<Revealer>,
    find_entry: Option<SearchEntry>,
    replace_entry: Option<Entry>,
    find_prev_button: Option<Button>,
    find_next_button: Option<Button>,
    replace_button: Option<Button>,
    replace_all_button: Option<Button>,
    status_label: Option<Label>,
    cursor_position_label: Option<Label>,
    word_count_label: Option<Label>,

    documents: Rc<RefCell<Vec<Document>>>,
    active_document_index: RefCell<Option<usize>>,
    tab_labels: Rc<RefCell<HashMap<usize, Label>>>,
}

pub struct NotepadWindow {
    pub window: ApplicationWindow,
    inner: Rc<RefCell<NotepadWindowInner>>,
}

impl NotepadWindow {
    pub fn new(app: &Application) -> Self {
        let window = ApplicationWindow::new(app);
        window.set_default_size(900, 600);
        window.set_title(Some("LEOS Notepad"));

        // Apply LEOS theme
        let settings = gtk4::Settings::default().unwrap();
        settings.set_gtk_theme_name(Some("Adwaita"));
        settings.set_gtk_application_prefer_dark_theme(true);

        let inner = Rc::new(RefCell::new(NotepadWindowInner::default()));

        let this = Self {
            window: window.clone(),
            inner: inner.clone(),
        };

        this.setup_ui();
        this
    }

    fn setup_ui(&self) {
        // Create main layout
        let main_box = Box::new(Orientation::Vertical, 0);

        // Header bar
        let header = HeaderBar::new();
        header.set_show_title_buttons(true);

        // New tab button
        let new_tab_btn = Button::from_icon_name("tab-new-symbolic");
        new_tab_btn.set_tooltip_text(Some("New Tab"));
        new_tab_btn.add_css_class("flat");
        header.pack_start(&new_tab_btn);

        // Notebook for tabs
        let notebook = Notebook::new();
        notebook.set_show_tabs(true);
        notebook.set_show_border(false);
        self.inner.borrow_mut().notebook = Some(notebook.clone());
        header.set_title_widget(Some(&notebook));

        self.window.set_titlebar(Some(&header));

        // Main content area
        let content_box = Box::new(Orientation::Vertical, 0);

        // Tab stack
        let tab_stack = Stack::new();
        tab_stack.set_transition_type(gtk4::StackTransitionType::SlideLeftRight);
        tab_stack.set_transition_duration(200);
        self.inner.borrow_mut().tab_stack = Some(tab_stack.clone());

        content_box.append(&tab_stack);

        // Find panel (revealer)
        let find_revealer = Revealer::new();
        find_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
        find_revealer.set_transition_duration(200);
        find_revealer.set_reveal_child(false);
        self.inner.borrow_mut().find_panel = Some(find_revealer.clone());

        let find_box = Box::new(Orientation::Horizontal, 6);
        find_box.set_margin_top(6);
        find_box.set_margin_bottom(6);
        find_box.set_margin_start(12);
        find_box.set_margin_end(12);

        let find_label = Label::new(Some("Find:"));
        find_box.append(&find_label);

        let find_entry = SearchEntry::new();
        find_entry.set_placeholder_text(Some("Search..."));
        find_entry.set_hexpand(true);
        self.inner.borrow_mut().find_entry = Some(find_entry.clone());
        find_box.append(&find_entry);

        let replace_entry = Entry::new();
        replace_entry.set_placeholder_text(Some("Replace with..."));
        replace_entry.set_width_chars(20);
        self.inner.borrow_mut().replace_entry = Some(replace_entry.clone());
        find_box.append(&replace_entry);

        let find_prev_btn = Button::with_label("Prev");
        self.inner.borrow_mut().find_prev_button = Some(find_prev_btn.clone());
        find_box.append(&find_prev_btn);

        let find_next_btn = Button::with_label("Next");
        self.inner.borrow_mut().find_next_button = Some(find_next_btn.clone());
        find_box.append(&find_next_btn);

        let replace_btn = Button::with_label("Replace");
        self.inner.borrow_mut().replace_button = Some(replace_btn.clone());
        find_box.append(&replace_btn);

        let replace_all_btn = Button::with_label("Replace All");
        self.inner.borrow_mut().replace_all_button = Some(replace_all_btn.clone());
        find_box.append(&replace_all_btn);

        let close_find_btn = Button::from_icon_name("window-close-symbolic");
        close_find_btn.add_css_class("flat");
        find_box.append(&close_find_btn);

        let find_revealer = Revealer::new();
        find_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
        find_revealer.set_transition_duration(200);
        find_revealer.set_reveal_child(false);
        find_revealer.set_child(Some(&find_box));
        self.inner.borrow_mut().find_panel = Some(find_revealer.clone());
        content_box.prepend(&find_revealer);

        // Status bar
        let status_bar = Box::new(Orientation::Horizontal, 12);
        status_bar.add_css_class("statusbar");
        status_bar.set_margin_start(12);
        status_bar.set_margin_end(12);
        status_bar.set_margin_top(4);
        status_bar.set_margin_bottom(4);

        let status_label = Label::new(Some("Ready"));
        status_label.set_hexpand(true);
        status_label.set_xalign(0.0);
        self.inner.borrow_mut().status_label = Some(status_label.clone());
        status_bar.append(&status_label);

        let cursor_label = Label::new(Some("Ln 1, Col 1"));
        self.inner.borrow_mut().cursor_position_label = Some(cursor_label.clone());
        status_bar.append(&cursor_label);

        let word_count_label = Label::new(Some("0 words, 0 chars"));
        self.inner.borrow_mut().word_count_label = Some(word_count_label.clone());
        status_bar.append(&word_count_label);

        content_box.append(&status_bar);

        main_box.append(&content_box);
        self.window.set_child(Some(&main_box));

        // Connect signals
        let this = self.clone();
        new_tab_btn.connect_clicked(move |_| {
            this.new_document();
        });

        let this = self.clone();
        close_find_btn.connect_clicked(move |_| {
            if let Some(panel) = this.inner.borrow().find_panel.as_ref() {
                panel.set_reveal_child(false);
            }
        });

        if let Some(entry) = self.inner.borrow().find_entry.as_ref() {
            let this = self.clone();
            entry.connect_search_changed(move |entry| {
                this.on_find_changed(entry.text().to_string());
            });
        }

        if let Some(btn) = self.inner.borrow().find_prev_button.as_ref() {
            let this = self.clone();
            btn.connect_clicked(move |_| {
                this.find_prev();
            });
        }

        if let Some(btn) = self.inner.borrow().find_next_button.as_ref() {
            let this = self.clone();
            btn.connect_clicked(move |_| {
                this.find_next();
            });
        }

        if let Some(btn) = self.inner.borrow().replace_button.as_ref() {
            let this = self.clone();
            btn.connect_clicked(move |_| {
                this.replace();
            });
        }

        if let Some(btn) = self.inner.borrow().replace_all_button.as_ref() {
            let this = self.clone();
            btn.connect_clicked(move |_| {
                this.replace_all();
            });
        }

        // Set initial tab
        self.new_document();
    }

    pub fn new_document(&self) {
        let document = Document::new();
        let page_num = self.inner.borrow().documents.borrow().len();

        if let (Some(tab_stack), Some(notebook)) = (
            self.inner.borrow().tab_stack.as_ref(),
            self.inner.borrow().notebook.as_ref(),
        ) {
            let page_name = format!("page-{}", page_num);
            tab_stack.add_named(&document.scrolled, Some(&page_name));

            let tab_label = Label::new(Some("Untitled"));
            notebook.append_page(&document.scrolled, Some(&tab_label));
            self.inner
                .borrow()
                .tab_labels
                .borrow_mut()
                .insert(page_num, tab_label);
            notebook.set_current_page(Some(page_num as u32));
            tab_stack.set_visible_child(&document.scrolled);
        }

        // Connect buffer changed signal
        let buffer = document.buffer.clone();
        let inner = self.inner.clone();
        let this = self.clone();
        buffer.connect_changed(move |_| {
            if let Some(idx) = *inner.borrow().active_document_index.borrow() {
                if let Some(doc) = inner.borrow().documents.borrow_mut().get_mut(idx) {
                    doc.is_modified = true;
                    // Update tab title
                    if let Some(doc) = inner.borrow().documents.borrow().get(idx) {
                        if let Some(label) = inner.borrow().tab_labels.borrow().get(&idx) {
                            label.set_text(&doc.tab_title());
                        }
                    }
                }
                // Update status bar
                this.update_status_bar();
            }
        });

        self.inner
            .borrow_mut()
            .documents
            .borrow_mut()
            .push(document);
        self.inner
            .borrow_mut()
            .active_document_index
            .replace(Some(page_num));

        self.update_status_bar();
    }

    pub fn open_file(&self, path: &PathBuf) {
        match Document::from_file(path) {
            Ok(document) => {
                let page_num = self.inner.borrow().documents.borrow().len();

                if let (Some(tab_stack), Some(notebook)) = (
                    self.inner.borrow().tab_stack.as_ref(),
                    self.inner.borrow().notebook.as_ref(),
                ) {
                    let page_name = format!("page-{}", page_num);
                    tab_stack.add_named(&document.scrolled, Some(&page_name));

                    let file_name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Untitled");
                    let tab_label = Label::new(Some(file_name));
                    notebook.append_page(&document.scrolled, Some(&tab_label));
                    self.inner
                        .borrow()
                        .tab_labels
                        .borrow_mut()
                        .insert(page_num, tab_label);
                    notebook.set_current_page(Some(page_num as u32));
                    tab_stack.set_visible_child(&document.scrolled);
                }

                // Connect buffer changed signal
                let buffer = document.buffer.clone();
                let inner = self.inner.clone();
                let this = self.clone();
                buffer.connect_changed(move |_| {
                    if let Some(idx) = *inner.borrow().active_document_index.borrow() {
                        if let Some(doc) = inner.borrow().documents.borrow_mut().get_mut(idx) {
                            doc.is_modified = true;
                            // Update tab title
                            if let Some(doc) = inner.borrow().documents.borrow().get(idx) {
                                if let Some(label) = inner.borrow().tab_labels.borrow().get(&idx) {
                                    label.set_text(&doc.tab_title());
                                }
                            }
                        }
                        // Update status bar
                        this.update_status_bar();
                    }
                });

                self.inner
                    .borrow_mut()
                    .documents
                    .borrow_mut()
                    .push(document);
                self.inner
                    .borrow_mut()
                    .active_document_index
                    .replace(Some(page_num));

                self.update_status_bar();
            }
            Err(e) => {
                eprintln!("Failed to open file: {}", e);
            }
        }
    }

    pub fn save_document(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow_mut().get_mut(idx) {
                if let Some(path) = doc.file_path.clone() {
                    if doc.save_to_path(&path).is_ok() {
                        // Update tab title
                        if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                            if let Some(label) = self.inner.borrow().tab_labels.borrow().get(&idx) {
                                label.set_text(&doc.tab_title());
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn save_as_dialog(&self) {
        let dialog = FileDialog::new();
        dialog.set_title("Save As");

        let window = self.window.upcast_ref::<gtk4::Window>();
        let this = self.clone();
        dialog.save(Some(window), None::<&gio::Cancellable>, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    this.save_as_to_path(&path);
                }
            }
        });
    }

    fn save_as_to_path(&self, path: &PathBuf) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow_mut().get_mut(idx) {
                if doc.save_to_path(path).is_ok() {
                    // Update tab title
                    if let (Some(notebook), Some(doc)) = (
                        self.inner.borrow().notebook.as_ref(),
                        self.inner.borrow().documents.borrow().get(idx),
                    ) {
                        if let Some(page) = notebook.nth_page(Some(idx as u32)) {
                            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                                if let Some(label) =
                                    self.inner.borrow().tab_labels.borrow().get(&idx)
                                {
                                    label.set_text(&doc.tab_title());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn close_current_tab(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            let docs_len = self.inner.borrow().documents.borrow().len();
            if docs_len <= 1 {
                // Don't close the last tab, just clear it
                return;
            }

            // Remove from stack
            let page_name = format!("page-{}", idx);
            if let Some(tab_stack) = self.inner.borrow().tab_stack.as_ref() {
                if let Some(child) = tab_stack.child_by_name(&page_name) {
                    tab_stack.remove(&child);
                }
            }

            // Remove from notebook
            if let Some(notebook) = self.inner.borrow().notebook.as_ref() {
                notebook.remove_page(Some(idx as u32));
            }

            // Remove from documents
            self.inner.borrow_mut().documents.borrow_mut().remove(idx);

            // Update active index
            let new_idx = idx.min(self.inner.borrow().documents.borrow().len() - 1);
            self.inner
                .borrow_mut()
                .active_document_index
                .replace(Some(new_idx));

            // Update stack visible child
            if new_idx < self.inner.borrow().documents.borrow().len() {
                let page_name = format!("page-{}", new_idx);
                if let Some(tab_stack) = self.inner.borrow().tab_stack.as_ref() {
                    if let Some(child) = tab_stack.child_by_name(&page_name) {
                        tab_stack.set_visible_child(&child);
                    }
                }
                if let Some(notebook) = self.inner.borrow().notebook.as_ref() {
                    notebook.set_current_page(Some(new_idx as u32));
                }
            }

            self.update_status_bar();
        }
    }

    pub fn undo(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                doc.buffer.undo();
            }
        }
    }

    pub fn redo(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                doc.buffer.redo();
            }
        }
    }

    pub fn cut(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                if let Some(display) = gtk4::gdk::Display::default() {
                    let clipboard = display.clipboard();
                    doc.buffer.cut_clipboard(&clipboard, true);
                }
            }
        }
    }

    pub fn copy(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                if let Some(display) = gtk4::gdk::Display::default() {
                    let clipboard = display.clipboard();
                    doc.buffer.copy_clipboard(&clipboard);
                }
            }
        }
    }

    pub fn paste(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                if let Some(display) = gtk4::gdk::Display::default() {
                    let clipboard = display.clipboard();
                    doc.buffer.paste_clipboard(&clipboard, None, true);
                }
            }
        }
    }

    pub fn show_find_panel(&self) {
        if let Some(panel) = self.inner.borrow().find_panel.as_ref() {
            panel.set_reveal_child(true);
        }
        if let Some(entry) = self.inner.borrow().find_entry.as_ref() {
            entry.grab_focus();
        }
    }

    pub fn show_replace_panel(&self) {
        if let Some(panel) = self.inner.borrow().find_panel.as_ref() {
            panel.set_reveal_child(true);
        }
        if let Some(entry) = self.inner.borrow().replace_entry.as_ref() {
            entry.grab_focus();
        }
    }

    pub fn show_preferences(&self) {
        // TODO: Implement preferences dialog
    }

    pub fn open_file_dialog(&self) {
        let dialog = FileDialog::new();
        dialog.set_title("Open File");

        let window = self.window.upcast_ref::<gtk4::Window>();
        let this = self.clone();
        dialog.open(Some(window), None::<&gio::Cancellable>, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    this.open_file(&path);
                }
            }
        });
    }

    fn on_find_changed(&self, _query: String) {
        // TODO: Implement find highlighting
    }

    fn find_prev(&self) {
        // TODO: Implement find previous
    }

    fn find_next(&self) {
        // TODO: Implement find next
    }

    fn replace(&self) {
        // TODO: Implement replace
    }

    fn replace_all(&self) {
        // TODO: Implement replace all
    }

    fn update_status_bar(&self) {
        if let Some(idx) = *self.inner.borrow().active_document_index.borrow() {
            if let Some(doc) = self.inner.borrow().documents.borrow().get(idx) {
                let (line_count, word_count, char_count) = doc.counts();
                let (cursor_line, cursor_col) = doc.cursor_position();

                if let Some(label) = self.inner.borrow().status_label.as_ref() {
                    label.set_text(&format!("{} lines", line_count));
                }
                if let Some(label) = self.inner.borrow().cursor_position_label.as_ref() {
                    label.set_text(&format!("Ln {}, Col {}", cursor_line, cursor_col));
                }
                if let Some(label) = self.inner.borrow().word_count_label.as_ref() {
                    label.set_text(&format!("{} words, {} chars", word_count, char_count));
                }
            }
        } else {
            if let Some(label) = self.inner.borrow().status_label.as_ref() {
                label.set_text("No document");
            }
            if let Some(label) = self.inner.borrow().cursor_position_label.as_ref() {
                label.set_text("");
            }
            if let Some(label) = self.inner.borrow().word_count_label.as_ref() {
                label.set_text("");
            }
        }
    }

    pub fn present(&self) {
        self.window.present();
    }
}

impl Clone for NotepadWindow {
    fn clone(&self) -> Self {
        Self {
            window: self.window.clone(),
            inner: self.inner.clone(),
        }
    }
}
