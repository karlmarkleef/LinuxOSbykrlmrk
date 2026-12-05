//! Document management for LEOS Notepad

use gtk4::prelude::*;
use gtk4::{ScrolledWindow, TextIter};
use sourceview5::prelude::*;
use sourceview5::{Buffer, LanguageManager, SmartHomeEndType, View};
use std::path::PathBuf;

/// A document in the notepad
pub struct Document {
    pub buffer: Buffer,
    pub view: View,
    pub scrolled: ScrolledWindow,
    pub file_path: Option<PathBuf>,
    pub is_modified: bool,
    pub language_id: Option<String>,
}

impl Document {
    /// Create a new empty document
    pub fn new() -> Self {
        let buffer = Buffer::new(None);
        let language_manager = LanguageManager::new();
        let language: Option<sourceview5::Language> =
            language_manager.guess_language(None::<&std::path::Path>, None);
        if let Some(lang) = language {
            buffer.set_language(Some(&lang));
        }

        let view = View::with_buffer(&buffer);
        view.set_show_line_numbers(true);
        view.set_highlight_current_line(true);
        view.set_monospace(true);
        view.set_tab_width(4);
        view.set_insert_spaces_instead_of_tabs(true);
        view.set_indent_width(4);
        view.set_auto_indent(true);
        view.set_smart_home_end(SmartHomeEndType::Always);

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&view));
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

        Self {
            buffer,
            view,
            scrolled,
            file_path: None,
            is_modified: false,
            language_id: None,
        }
    }

    /// Create a document from a file
    pub fn from_file(path: &PathBuf) -> Result<Self, std::io::Error> {
        let content = std::fs::read_to_string(path)?;
        let buffer = Buffer::new(None);
        buffer.set_text(&content);

        let language_manager = LanguageManager::new();
        let language: Option<sourceview5::Language> =
            language_manager.guess_language(Some(path.as_path()), None);
        let language_id = language.as_ref().map(|l| l.id().to_string());
        if let Some(lang) = language {
            buffer.set_language(Some(&lang));
        }

        let view = View::with_buffer(&buffer);
        view.set_show_line_numbers(true);
        view.set_highlight_current_line(true);
        view.set_monospace(true);
        view.set_tab_width(4);
        view.set_insert_spaces_instead_of_tabs(true);
        view.set_indent_width(4);
        view.set_auto_indent(true);
        view.set_smart_home_end(SmartHomeEndType::Always);

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&view));
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

        Ok(Self {
            buffer,
            view,
            scrolled,
            file_path: Some(path.clone()),
            is_modified: false,
            language_id,
        })
    }

    /// Get the document title for the tab
    pub fn tab_title(&self) -> String {
        let base_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");

        if self.is_modified {
            format!("● {}", base_name)
        } else {
            base_name.to_string()
        }
    }

    /// Save the document to its file path
    pub fn save(&mut self) -> Result<(), std::io::Error> {
        if let Some(path) = self.file_path.clone() {
            self.save_to_path(&path)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "No file path",
            ))
        }
    }

    /// Save the document to a specific path
    pub fn save_to_path(&mut self, path: &PathBuf) -> Result<(), std::io::Error> {
        let text = self
            .buffer
            .text(&self.buffer.start_iter(), &self.buffer.end_iter(), false);
        std::fs::write(path, text.as_str())?;
        self.file_path = Some(path.clone());
        self.is_modified = false;
        Ok(())
    }

    /// Get word and character count
    pub fn counts(&self) -> (usize, usize, usize) {
        let text = self
            .buffer
            .text(&self.buffer.start_iter(), &self.buffer.end_iter(), false);
        let char_count = text.chars().count();
        let word_count = text.split_whitespace().count();
        let line_count = text.lines().count();
        (line_count, word_count, char_count)
    }

    /// Get cursor position (line, column)
    pub fn cursor_position(&self) -> (i32, i32) {
        let cursor_offset = self.buffer.cursor_position();
        let iter = self.buffer.iter_at_offset(cursor_offset);
        let line = iter.line() + 1;
        let col = iter.line_offset() + 1;
        (line, col)
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}
