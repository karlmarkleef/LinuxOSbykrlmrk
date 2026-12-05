//! LEOS Paint - Basic drawing and image editing application for Mark Linux

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

mod window;

pub use window::PaintWindow;

/// The main Paint application.
pub struct PaintApplication {
    app: gtk4::Application,
}

impl PaintApplication {
    /// Create a new Paint application.
    pub fn new(application_id: &str) -> Self {
        let app = gtk4::Application::new(Some(application_id), gio::ApplicationFlags::HANDLES_OPEN);

        app.connect_startup(|app| {
            Self::setup_actions(app);
            Self::setup_accelerators(app);
        });

        app.connect_activate(|app| {
            Self::on_activate(app);
        });

        app.connect_open(|app, files, _hint| {
            Self::on_open(app, files);
        });

        Self { app }
    }

    fn setup_actions(app: &gtk4::Application) {
        // New canvas
        let new_action = gio::SimpleAction::new("new", None);
        new_action.connect_activate(move |_action, _param| {
            if let Some(paint) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                paint.new_canvas();
            }
        });
        app.add_action(&new_action);

        // Open file
        let open_action = gio::SimpleAction::new("open", None);
        open_action.connect_activate(move |_action, _param| {
            if let Some(paint) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                paint.open_file_dialog();
            }
        });
        app.add_action(&open_action);

        // Save
        let save_action = gio::SimpleAction::new("save", None);
        save_action.connect_activate(move |_action, _param| {
            if let Some(paint) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                paint.save_image();
            }
        });
        app.add_action(&save_action);

        // Save As
        let save_as_action = gio::SimpleAction::new("save-as", None);
        save_as_action.connect_activate(move |_action, _param| {
            if let Some(paint) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                paint.save_as_dialog();
            }
        });
        app.add_action(&save_as_action);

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
            if let Some(paint) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                paint.undo();
            }
        });
        app.add_action(&undo_action);

        // Redo
        let redo_action = gio::SimpleAction::new("redo", None);
        redo_action.connect_activate(move |_action, _param| {
            if let Some(paint) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                paint.redo();
            }
        });
        app.add_action(&redo_action);

        // Cut
        let cut_action = gio::SimpleAction::new("cut", None);
        cut_action.connect_activate(move |_action, _param| {
            // TODO: Implement cut
        });
        app.add_action(&cut_action);

        // Copy
        let copy_action = gio::SimpleAction::new("copy", None);
        copy_action.connect_activate(move |_action, _param| {
            // TODO: Implement copy
        });
        app.add_action(&copy_action);

        // Paste
        let paste_action = gio::SimpleAction::new("paste", None);
        paste_action.connect_activate(move |_action, _param| {
            // TODO: Implement paste
        });
        app.add_action(&paste_action);

        // Preferences
        let preferences_action = gio::SimpleAction::new("preferences", None);
        preferences_action.connect_activate(move |_action, _param| {
            // TODO: Implement preferences
        });
        app.add_action(&preferences_action);
    }

    fn setup_accelerators(app: &gtk4::Application) {
        app.set_accels_for_action("app.new", &["<Primary>n"]);
        app.set_accels_for_action("app.open", &["<Primary>o"]);
        app.set_accels_for_action("app.save", &["<Primary>s"]);
        app.set_accels_for_action("app.save-as", &["<Primary><Shift>s"]);
        app.set_accels_for_action("app.quit", &["<Primary>q"]);
        app.set_accels_for_action("app.undo", &["<Primary>z"]);
        app.set_accels_for_action("app.redo", &["<Primary><Shift>z"]);
        app.set_accels_for_action("app.cut", &["<Primary>x"]);
        app.set_accels_for_action("app.copy", &["<Primary>c"]);
        app.set_accels_for_action("app.paste", &["<Primary>v"]);
        app.set_accels_for_action("app.preferences", &["<Primary>comma"]);
    }

    fn on_activate(app: &gtk4::Application) {
        let window = window::PaintWindow::new(app);
        CURRENT_WINDOW.with(|cell| *cell.borrow_mut() = Some(window.clone()));
        window.present();
    }

    fn on_open(app: &gtk4::Application, files: &[gio::File]) {
        let window = window::PaintWindow::new(app);
        CURRENT_WINDOW.with(|cell| *cell.borrow_mut() = Some(window.clone()));
        for file in files {
            if let Some(path) = file.path() {
                window.open_image(&path);
            }
        }
        window.present();
    }

    /// Run the application.
    pub fn run(&self, args: &[String]) -> i32 {
        self.app.run_with_args(args).into()
    }
}

use std::cell::RefCell;
use std::thread_local;

thread_local! {
    static CURRENT_WINDOW: RefCell<Option<window::PaintWindow>> = RefCell::new(None);
}
