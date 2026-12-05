//! LEOS Notepad - Lightweight text editor for Mark Linux

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::thread_local;

mod document;
mod window;

pub use window::NotepadWindow;

thread_local! {
    static CURRENT_WINDOW: RefCell<Option<NotepadWindow>> = RefCell::new(None);
}

/// The main Notepad application.
pub struct NotepadApplication {
    app: gtk4::Application,
}

impl NotepadApplication {
    /// Create a new Notepad application.
    pub fn new(application_id: &str) -> Self {
        let app = gtk4::Application::new(Some(application_id), gio::ApplicationFlags::HANDLES_OPEN);

        app.connect_startup(|app| {
            Self::setup_actions(app);
            Self::setup_accelerators(app);
        });

        app.connect_activate(|app| {
            let window = window::NotepadWindow::new(app);
            CURRENT_WINDOW.with(|cell| *cell.borrow_mut() = Some(window.clone()));
            window.present();
        });

        app.connect_open(|app, files, _hint| {
            let window = window::NotepadWindow::new(app);
            CURRENT_WINDOW.with(|cell| *cell.borrow_mut() = Some(window.clone()));
            for file in files {
                if let Some(path) = file.path() {
                    window.open_file(&path);
                }
            }
            window.present();
        });

        Self { app }
    }

    fn setup_actions(app: &gtk4::Application) {
        // New document
        let new_action = gio::SimpleAction::new("new", None);
        new_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.new_document();
                }
            });
        });
        app.add_action(&new_action);

        // Open file
        let open_action = gio::SimpleAction::new("open", None);
        open_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.open_file_dialog();
                }
            });
        });
        app.add_action(&open_action);

        // Save
        let save_action = gio::SimpleAction::new("save", None);
        save_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.save_document();
                }
            });
        });
        app.add_action(&save_action);

        // Save As
        let save_as_action = gio::SimpleAction::new("save-as", None);
        save_as_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.save_as_dialog();
                }
            });
        });
        app.add_action(&save_as_action);

        // Close tab
        let close_action = gio::SimpleAction::new("close", None);
        close_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.close_current_tab();
                }
            });
        });
        app.add_action(&close_action);

        // Quit
        let quit_action = gio::SimpleAction::new("quit", None);
        let app_weak = app.downgrade();
        quit_action.connect_activate(move |_action, _param| {
            if let Some(app) = app_weak.upgrade() {
                app.quit();
            }
        });
        app.add_action(&quit_action);

        // Undo
        let undo_action = gio::SimpleAction::new("undo", None);
        undo_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.undo();
                }
            });
        });
        app.add_action(&undo_action);

        // Redo
        let redo_action = gio::SimpleAction::new("redo", None);
        redo_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.redo();
                }
            });
        });
        app.add_action(&redo_action);

        // Cut
        let cut_action = gio::SimpleAction::new("cut", None);
        cut_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.cut();
                }
            });
        });
        app.add_action(&cut_action);

        // Copy
        let copy_action = gio::SimpleAction::new("copy", None);
        copy_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.copy();
                }
            });
        });
        app.add_action(&copy_action);

        // Paste
        let paste_action = gio::SimpleAction::new("paste", None);
        paste_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.paste();
                }
            });
        });
        app.add_action(&paste_action);

        // Find
        let find_action = gio::SimpleAction::new("find", None);
        find_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.show_find_panel();
                }
            });
        });
        app.add_action(&find_action);

        // Replace
        let replace_action = gio::SimpleAction::new("replace", None);
        replace_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.show_replace_panel();
                }
            });
        });
        app.add_action(&replace_action);

        // Preferences
        let preferences_action = gio::SimpleAction::new("preferences", None);
        preferences_action.connect_activate(move |_action, _param| {
            CURRENT_WINDOW.with(|cell| {
                if let Some(notepad) = cell.borrow().as_ref() {
                    notepad.show_preferences();
                }
            });
        });
        app.add_action(&preferences_action);
    }

    fn setup_accelerators(app: &gtk4::Application) {
        app.set_accels_for_action("app.new", &["<Primary>n"]);
        app.set_accels_for_action("app.open", &["<Primary>o"]);
        app.set_accels_for_action("app.save", &["<Primary>s"]);
        app.set_accels_for_action("app.save-as", &["<Primary><Shift>s"]);
        app.set_accels_for_action("app.close", &["<Primary>w"]);
        app.set_accels_for_action("app.quit", &["<Primary>q"]);
        app.set_accels_for_action("app.undo", &["<Primary>z"]);
        app.set_accels_for_action("app.redo", &["<Primary><Shift>z"]);
        app.set_accels_for_action("app.cut", &["<Primary>x"]);
        app.set_accels_for_action("app.copy", &["<Primary>c"]);
        app.set_accels_for_action("app.paste", &["<Primary>v"]);
        app.set_accels_for_action("app.find", &["<Primary>f"]);
        app.set_accels_for_action("app.replace", &["<Primary>h"]);
        app.set_accels_for_action("app.preferences", &["<Primary>comma"]);
    }

    /// Run the application.
    pub fn run(&self, args: &[String]) -> i32 {
        self.app.run_with_args(args).into()
    }
}
