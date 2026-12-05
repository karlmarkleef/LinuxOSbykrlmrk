//! LEOS Screenshot - native Wayland screenshot capture and annotation for
//! Mark Linux.

mod capture;
mod config;
mod dialogs;
mod editor;
mod window;

pub use capture::{CaptureError, CaptureMode, CaptureResult};
pub use config::{OutputFormat, ScreenshotConfig};
pub use window::ScreenshotWindow;

use gtk4::gio;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::thread_local;

/// Application identifier used by the desktop entry and GApplication.
pub const APP_ID: &str = "org.leos.Screenshot";

/// Command-line options understood by `leos-screenshot`.
#[derive(Debug, Clone, Default)]
pub struct Startup {
    /// Capture immediately in this mode instead of presenting the window.
    pub capture: Option<CaptureMode>,
    /// Override the configured countdown for this invocation.
    pub delay: Option<u32>,
    /// Copy the capture to the clipboard automatically.
    pub clipboard: bool,
    /// Monitor name for `--capture=monitor`.
    pub monitor: Option<String>,
    /// Image files to open in the editor.
    pub files: Vec<PathBuf>,
}

impl Startup {
    /// Parse the process arguments.
    pub fn parse() -> Result<Self, String> {
        let mut startup = Self::default();
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "-h" | "--help" => {
                    print_help();
                    std::process::exit(0);
                }
                "-V" | "--version" => {
                    println!("leos-screenshot {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0);
                }
                "--clipboard" => startup.clipboard = true,
                "--" => {
                    startup.files.extend(arguments.map(PathBuf::from));
                    break;
                }
                "--capture" => {
                    let value = arguments
                        .next()
                        .ok_or_else(|| "--capture requires a value".to_string())?;
                    startup.capture = Some(
                        CaptureMode::from_cli(&value)
                            .ok_or_else(|| format!("Unknown capture mode: {value}"))?,
                    );
                }
                "--delay" => {
                    let value = arguments
                        .next()
                        .ok_or_else(|| "--delay requires a number".to_string())?;
                    startup.delay = Some(
                        value
                            .parse()
                            .map_err(|_| format!("Invalid delay: {value}"))?,
                    );
                }
                "--monitor" => {
                    startup.monitor = Some(
                        arguments
                            .next()
                            .ok_or_else(|| "--monitor requires a name".to_string())?,
                    );
                }
                _ if argument.starts_with("--capture=") => {
                    let value = &argument["--capture=".len()..];
                    startup.capture = Some(
                        CaptureMode::from_cli(value)
                            .ok_or_else(|| format!("Unknown capture mode: {value}"))?,
                    );
                }
                _ if argument.starts_with("--delay=") => {
                    let value = &argument["--delay=".len()..];
                    startup.delay = Some(
                        value
                            .parse()
                            .map_err(|_| format!("Invalid delay: {value}"))?,
                    );
                }
                _ if argument.starts_with("--monitor=") => {
                    startup.monitor = Some(argument["--monitor=".len()..].to_string());
                }
                _ if argument.starts_with('-') => {
                    return Err(format!("Unknown option: {argument}"));
                }
                _ => startup.files.push(PathBuf::from(argument)),
            }
        }
        Ok(startup)
    }
}

fn print_help() {
    println!(
        "LEOS Screenshot {}\n\
         Native Wayland screenshot capture and annotation for Mark Linux.\n\n\
         USAGE:\n\
           leos-screenshot [OPTIONS] [FILE...]\n\n\
         OPTIONS:\n\
           --capture=MODE   Capture immediately: fullscreen, region, window,\n\
                            select-window, monitor, all\n\
           --monitor=NAME   Monitor for --capture=monitor\n\
           --delay=SECONDS  Countdown before capture\n\
           --clipboard      Copy the capture to the clipboard\n\
           -h, --help       Show this help\n\
           -V, --version    Show the version",
        env!("CARGO_PKG_VERSION")
    );
}

thread_local! {
    static CURRENT_WINDOW: RefCell<Option<ScreenshotWindow>> = const { RefCell::new(None) };
}

/// The GTK application wrapper.
pub struct ScreenshotApplication {
    app: gtk4::Application,
}

impl ScreenshotApplication {
    /// Create the application.
    pub fn new(startup: Startup) -> Self {
        let app = gtk4::Application::builder()
            .application_id(APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();

        app.connect_startup(|app| {
            leos_design::theme::install();
            setup_actions(app);
            setup_accelerators(app);
        });

        app.connect_activate(move |app| {
            if let Some(window) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
                window.present();
                return;
            }
            let window = ScreenshotWindow::new(app, startup.clone());
            CURRENT_WINDOW.with(|cell| *cell.borrow_mut() = Some(window.clone()));
            window.start();
        });

        Self { app }
    }

    /// Run the GTK main loop.
    pub fn run(&self) -> i32 {
        self.app.run_with_args::<&str>(&[]).into()
    }
}

fn add_action(app: &gtk4::Application, name: &str, callback: impl Fn(&ScreenshotWindow) + 'static) {
    let action = gio::SimpleAction::new(name, None);
    action.connect_activate(move |_, _| {
        if let Some(window) = CURRENT_WINDOW.with(|cell| cell.borrow().clone()) {
            callback(&window);
        }
    });
    app.add_action(&action);
}

fn setup_actions(app: &gtk4::Application) {
    add_action(app, "new", |window| window.present());
    add_action(app, "fullscreen", ScreenshotWindow::capture_fullscreen);
    add_action(app, "region", ScreenshotWindow::capture_region);
    add_action(app, "window", ScreenshotWindow::capture_active_window);
    add_action(
        app,
        "select-window",
        ScreenshotWindow::capture_selected_window,
    );
    add_action(app, "monitor", ScreenshotWindow::capture_monitor);
    add_action(app, "all-monitors", ScreenshotWindow::capture_all_monitors);
    add_action(app, "undo", ScreenshotWindow::undo);
    add_action(app, "redo", ScreenshotWindow::redo);
    add_action(app, "copy", |window| window.copy_to_clipboard(true));
    add_action(app, "save", ScreenshotWindow::save_quick);
    add_action(app, "save-as", ScreenshotWindow::save_as);
    add_action(app, "crop", ScreenshotWindow::crop_dialog);
    add_action(app, "resize", ScreenshotWindow::resize_dialog);
    add_action(app, "discard", ScreenshotWindow::discard_editor);
    add_action(app, "preferences", ScreenshotWindow::show_preferences);
    add_action(app, "shortcuts", ScreenshotWindow::show_shortcuts);
    add_action(app, "about", ScreenshotWindow::show_about);
    add_action(app, "zoom-in", ScreenshotWindow::zoom_in);
    add_action(app, "zoom-out", ScreenshotWindow::zoom_out);
    add_action(app, "zoom-fit", ScreenshotWindow::zoom_fit);

    let quit = gio::SimpleAction::new("quit", None);
    let app_weak = app.downgrade();
    quit.connect_activate(move |_, _| {
        if let Some(app) = app_weak.upgrade() {
            app.quit();
        }
    });
    app.add_action(&quit);
}

fn setup_accelerators(app: &gtk4::Application) {
    app.set_accels_for_action("app.new", &["Print"]);
    app.set_accels_for_action("app.fullscreen", &["<Control>Print"]);
    app.set_accels_for_action("app.region", &["<Shift>Print"]);
    app.set_accels_for_action("app.window", &["<Alt>Print"]);
    app.set_accels_for_action("app.quit", &["<Primary>q"]);
    app.set_accels_for_action("app.undo", &["<Primary>z"]);
    app.set_accels_for_action("app.redo", &["<Primary><Shift>z"]);
    app.set_accels_for_action("app.copy", &["<Primary>c"]);
    app.set_accels_for_action("app.save", &["<Primary>s"]);
    app.set_accels_for_action("app.save-as", &["<Primary><Shift>s"]);
    app.set_accels_for_action("app.preferences", &["<Primary>comma"]);
    app.set_accels_for_action("app.zoom-in", &["<Primary>plus", "<Primary>equal"]);
    app.set_accels_for_action("app.zoom-out", &["<Primary>minus"]);
    app.set_accels_for_action("app.zoom-fit", &["<Primary>0"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_modes_have_menu_labels() {
        let labels: Vec<&str> = CaptureMode::all().iter().map(|mode| mode.label()).collect();
        assert_eq!(labels.len(), 6);
        assert!(labels.contains(&"Region"));
        assert!(labels.contains(&"Select Window..."));
    }

    #[test]
    fn output_format_labels_match_extensions() {
        assert_eq!(OutputFormat::Png.extension(), "png");
        assert_eq!(OutputFormat::Jpeg.extension(), "jpg");
        assert_eq!(OutputFormat::Webp.extension(), "webp");
    }
}
