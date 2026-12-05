//! LEOS Screenshot main window: capture controls, preview, annotation
//! toolbar, save/copy/discard actions, recent screenshots, and countdown.

use crate::capture::{self, CaptureError, CaptureMode, Monitor, WindowInfo};
use crate::config::{OutputFormat, ScreenshotConfig};
use crate::dialogs;
use crate::editor::{Editor, Tool};
use crate::Startup;
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, ApplicationWindow, Box, Button, CheckButton, ColorDialogButton, CssProvider,
    DrawingArea, DropDown, EventControllerKey, EventControllerScroll, EventControllerScrollFlags,
    FileDialog, FileFilter, GestureClick, GestureDrag, HeaderBar, Image, Label, MenuButton,
    Orientation, ScrolledWindow, Separator, SpinButton, Stack, StringList,
    STYLE_PROVIDER_PRIORITY_APPLICATION,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const ZOOM_MIN: f64 = 0.05;
const ZOOM_MAX: f64 = 8.0;

/// Main application window. Cloning is cheap and shares all widget state.
pub struct ScreenshotWindow {
    inner: Rc<Inner>,
}

struct Inner {
    app: gtk4::Application,
    window: ApplicationWindow,
    config: RefCell<ScreenshotConfig>,
    editor: RefCell<Option<Editor>>,
    zoom: Cell<f64>,
    monitors: RefCell<Vec<Monitor>>,
    startup: Startup,

    stack: Stack,
    drawing: DrawingArea,
    scrolled: ScrolledWindow,
    status_label: Label,
    tool_label: Label,
    toolbar_zoom_label: Label,
    status_zoom_label: Label,
    recent_box: Box,
    recent_section: Box,

    mode_drop: DropDown,
    monitor_drop: DropDown,
    monitor_label: Label,
    delay_spin: SpinButton,
    cursor_switch: CheckButton,
    capture_button: Button,

    tool_buttons: RefCell<Vec<(Tool, gtk4::ToggleButton)>>,
    save_button: Button,
    save_as_button: Button,
    copy_button: Button,
    crop_button: Button,
    resize_button: Button,
    undo_button: Button,
    redo_button: Button,
    discard_button: Button,
}

impl Clone for ScreenshotWindow {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl ScreenshotWindow {
    /// Build the window and its widget tree.
    pub fn new(app: &gtk4::Application, startup: Startup) -> Self {
        install_css();

        let config = ScreenshotConfig::load();
        let window = ApplicationWindow::builder()
            .application(app)
            .title("LEOS Screenshot")
            .default_width(1180)
            .default_height(800)
            .build();
        window.add_css_class(leos_design::WINDOW_CLASS);

        let root = Box::new(Orientation::Vertical, 0);
        root.add_css_class(leos_design::ROOT_CLASS);

        let header = HeaderBar::new();
        let title = Label::new(Some("LEOS Screenshot"));
        title.add_css_class("leos-h3");
        header.set_title_widget(Some(&title));

        let menu = gio::Menu::new();
        menu.append(Some("Preferences"), Some("app.preferences"));
        menu.append(Some("Keyboard Shortcuts"), Some("app.shortcuts"));
        menu.append(Some("About LEOS Screenshot"), Some("app.about"));
        menu.append(Some("Quit"), Some("app.quit"));
        let menu_button = MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&menu)
            .tooltip_text("Menu")
            .build();
        header.pack_end(&menu_button);
        window.set_titlebar(Some(&header));

        // Capture controls.
        let capture_bar = Box::new(Orientation::Horizontal, 8);
        capture_bar.set_margin_top(8);
        capture_bar.set_margin_bottom(8);
        capture_bar.set_margin_start(12);
        capture_bar.set_margin_end(12);

        let mode_label = Label::new(Some("Mode"));
        mode_label.add_css_class("dim-label");
        capture_bar.append(&mode_label);
        let mode_labels = CaptureMode::all().map(CaptureMode::label);
        let mode_drop = DropDown::from_strings(&mode_labels);
        mode_drop.set_tooltip_text(Some("Choose what to capture"));
        capture_bar.append(&mode_drop);

        let monitor_label = Label::new(Some("Monitor"));
        monitor_label.add_css_class("dim-label");
        monitor_label.set_sensitive(false);
        capture_bar.append(&monitor_label);
        let monitor_drop = DropDown::from_strings(&["No monitors"]);
        monitor_drop.set_sensitive(false);
        monitor_drop.set_tooltip_text(Some("Monitor used by the Monitor capture mode"));
        capture_bar.append(&monitor_drop);

        let delay_label = Label::new(Some("Delay"));
        delay_label.add_css_class("dim-label");
        capture_bar.append(&delay_label);
        let delay_spin = SpinButton::new(
            Some(&Adjustment::new(
                config.capture_delay as f64,
                0.0,
                30.0,
                1.0,
                5.0,
                0.0,
            )),
            1.0,
            0,
        );
        delay_spin.set_width_chars(3);
        delay_spin.set_tooltip_text(Some("Countdown before the capture starts"));
        capture_bar.append(&delay_spin);

        let cursor_switch = CheckButton::with_label("Cursor");
        cursor_switch.set_active(config.show_cursor);
        cursor_switch.set_tooltip_text(Some("Include the mouse cursor in the capture"));
        capture_bar.append(&cursor_switch);

        let spacer = Box::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        capture_bar.append(&spacer);

        let capture_button = Button::with_label("Capture");
        capture_button.add_css_class("suggested-action");
        capture_button.set_tooltip_text(Some("Start the selected capture"));
        capture_bar.append(&capture_button);
        root.append(&capture_bar);
        root.append(&Separator::new(Orientation::Horizontal));

        // Editor toolbar, row one: annotation tools.
        let toolbar_tools = Box::new(Orientation::Horizontal, 6);
        toolbar_tools.set_margin_top(6);
        toolbar_tools.set_margin_bottom(3);
        toolbar_tools.set_margin_start(12);
        toolbar_tools.set_margin_end(12);

        let mut tool_buttons = Vec::new();
        let tools = [
            (
                Tool::Select,
                "select-rectangular-symbolic",
                "Select a crop region",
            ),
            (Tool::Arrow, "arrow-right-symbolic", "Draw an arrow"),
            (
                Tool::Rectangle,
                "draw-rectangle-symbolic",
                "Draw a rectangle",
            ),
            (Tool::Ellipse, "draw-ellipse-symbolic", "Draw an ellipse"),
            (Tool::Text, "format-text-symbolic", "Add text"),
            (Tool::Blur, "blur-symbolic", "Pixelate a region"),
            (Tool::Pen, "draw-freehand-symbolic", "Draw freehand"),
            (Tool::Eraser, "edit-erase-symbolic", "Erase an annotation"),
        ];
        for (tool, icon, tooltip) in tools {
            let button = gtk4::ToggleButton::new();
            button.set_tooltip_text(Some(tooltip));
            button.set_child(Some(&Image::from_icon_name(icon)));
            if tool == Tool::Select {
                button.set_active(true);
            }
            tool_buttons.push((tool, button.clone()));
            toolbar_tools.append(&button);
        }
        toolbar_tools.append(&Separator::new(Orientation::Vertical));

        let color_button = ColorDialogButton::new(None);
        color_button.set_rgba(&gdk::RGBA::new(1.0, 0.0, 0.0, 1.0));
        color_button.set_tooltip_text(Some("Annotation colour"));
        toolbar_tools.append(&color_button);

        let stroke_label = Label::new(Some("Stroke"));
        stroke_label.add_css_class("dim-label");
        toolbar_tools.append(&stroke_label);
        let stroke_spin = SpinButton::new(
            Some(&Adjustment::new(3.0, 1.0, 40.0, 1.0, 4.0, 0.0)),
            1.0,
            0,
        );
        stroke_spin.set_width_chars(3);
        stroke_spin.set_tooltip_text(Some("Stroke width in image pixels"));
        toolbar_tools.append(&stroke_spin);

        // Editor toolbar, row two: document actions and zoom.
        let toolbar_actions = Box::new(Orientation::Horizontal, 6);
        toolbar_actions.set_margin_top(3);
        toolbar_actions.set_margin_bottom(6);
        toolbar_actions.set_margin_start(12);
        toolbar_actions.set_margin_end(12);

        let undo_button = Button::from_icon_name("edit-undo-symbolic");
        undo_button.set_tooltip_text(Some("Undo (Ctrl+Z)"));
        let redo_button = Button::from_icon_name("edit-redo-symbolic");
        redo_button.set_tooltip_text(Some("Redo (Ctrl+Shift+Z)"));
        toolbar_actions.append(&undo_button);
        toolbar_actions.append(&redo_button);
        toolbar_actions.append(&Separator::new(Orientation::Vertical));

        let crop_button = Button::with_label("Crop");
        crop_button.set_tooltip_text(Some("Crop using the selected region"));
        let resize_button = Button::with_label("Resize");
        resize_button.set_tooltip_text(Some("Resize the flattened screenshot"));
        toolbar_actions.append(&crop_button);
        toolbar_actions.append(&resize_button);
        toolbar_actions.append(&Separator::new(Orientation::Vertical));

        let save_button = Button::from_icon_name("document-save-symbolic");
        save_button.set_tooltip_text(Some("Save to the configured folder (Ctrl+S)"));
        let save_as_button = Button::from_icon_name("document-save-as-symbolic");
        save_as_button.set_tooltip_text(Some("Save As (Ctrl+Shift+S)"));
        let copy_button = Button::from_icon_name("edit-copy-symbolic");
        copy_button.set_tooltip_text(Some("Copy image to the clipboard (Ctrl+C)"));
        let discard_button = Button::from_icon_name("window-close-symbolic");
        discard_button.set_tooltip_text(Some("Discard this screenshot (Esc)"));
        toolbar_actions.append(&save_button);
        toolbar_actions.append(&save_as_button);
        toolbar_actions.append(&copy_button);
        toolbar_actions.append(&discard_button);
        toolbar_actions.append(&Separator::new(Orientation::Vertical));

        let zoom_out = Button::from_icon_name("zoom-out-symbolic");
        zoom_out.set_tooltip_text(Some("Zoom out (Ctrl+-)"));
        let zoom_in = Button::from_icon_name("zoom-in-symbolic");
        zoom_in.set_tooltip_text(Some("Zoom in (Ctrl++)"));
        let zoom_fit = Button::with_label("Fit");
        zoom_fit.set_tooltip_text(Some("Fit the screenshot in the window"));
        let zoom_label = Label::new(Some("100%"));
        zoom_label.set_width_chars(6);
        toolbar_actions.append(&zoom_out);
        toolbar_actions.append(&zoom_label);
        toolbar_actions.append(&zoom_in);
        toolbar_actions.append(&zoom_fit);
        // Drawing area.
        let drawing = DrawingArea::new();
        drawing.set_content_width(960);
        drawing.set_content_height(540);
        drawing.set_hexpand(true);
        drawing.set_vexpand(true);
        drawing.set_can_focus(true);
        drawing.set_focus_on_click(true);
        drawing.set_cursor_from_name(Some("crosshair"));

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&drawing));
        scrolled.set_hexpand(true);
        scrolled.set_vexpand(true);

        let editor_page = Box::new(Orientation::Vertical, 0);
        editor_page.append(&toolbar_tools);
        editor_page.append(&toolbar_actions);
        editor_page.append(&scrolled);

        // Welcome page.
        let welcome = Box::new(Orientation::Vertical, 12);
        welcome.set_halign(gtk4::Align::Center);
        welcome.set_valign(gtk4::Align::Start);
        welcome.set_margin_top(40);
        welcome.set_margin_bottom(32);
        welcome.set_margin_start(24);
        welcome.set_margin_end(24);

        let welcome_icon = Image::from_icon_name("camera-photo-symbolic");
        welcome_icon.set_pixel_size(96);
        welcome_icon.set_halign(gtk4::Align::Center);
        welcome.append(&welcome_icon);

        let welcome_title = Label::new(Some("Take a screenshot"));
        welcome_title.add_css_class("leos-h1");
        welcome_title.set_halign(gtk4::Align::Center);
        welcome.append(&welcome_title);

        let welcome_hint = Label::new(Some(
            "Choose a capture mode above, then press Capture. The window hides while grim and slurp do their work.",
        ));
        welcome_hint.add_css_class("dim-label");
        welcome_hint.set_wrap(true);
        welcome_hint.set_justify(gtk4::Justification::Center);
        welcome_hint.set_max_width_chars(70);
        welcome.append(&welcome_hint);

        let shortcuts = Label::new(Some(
            "Print: open  •  Shift+Print: region  •  Alt+Print: active window  •  Ctrl+Print: full screen",
        ));
        shortcuts.add_css_class("dim-label");
        shortcuts.set_wrap(true);
        shortcuts.set_justify(gtk4::Justification::Center);
        welcome.append(&shortcuts);

        let recent_section = Box::new(Orientation::Vertical, 6);
        recent_section.set_margin_top(24);
        recent_section.set_halign(gtk4::Align::Fill);
        let recent_heading = Label::new(Some("Recent Screenshots"));
        recent_heading.add_css_class("leos-h3");
        recent_heading.set_xalign(0.0);
        recent_section.append(&recent_heading);
        let recent_box = Box::new(Orientation::Vertical, 2);
        recent_section.append(&recent_box);
        recent_section.set_visible(false);
        welcome.append(&recent_section);

        let welcome_scrolled = ScrolledWindow::new();
        welcome_scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        welcome_scrolled.set_child(Some(&welcome));

        let stack = Stack::new();
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.set_transition_duration(150);
        stack.add_named(&welcome_scrolled, Some("welcome"));
        stack.add_named(&editor_page, Some("editor"));
        stack.set_visible_child_name("welcome");

        // Status bar.
        let status_bar = Box::new(Orientation::Horizontal, 12);
        status_bar.set_margin_top(4);
        status_bar.set_margin_bottom(4);
        status_bar.set_margin_start(12);
        status_bar.set_margin_end(12);
        let tool_label = Label::new(Some("Tool: Select"));
        tool_label.add_css_class("dim-label");
        status_bar.append(&tool_label);
        let status_label = Label::new(Some("Ready"));
        status_label.set_hexpand(true);
        status_label.set_xalign(0.0);
        status_label.add_css_class("dim-label");
        status_bar.append(&status_label);
        let zoom_label_status = Label::new(Some("100%"));
        zoom_label_status.add_css_class("dim-label");
        status_bar.append(&zoom_label_status);

        root.append(&stack);
        root.append(&Separator::new(Orientation::Horizontal));
        root.append(&status_bar);
        window.set_child(Some(&root));

        let inner = Rc::new(Inner {
            app: app.clone(),
            window,
            config: RefCell::new(config),
            editor: RefCell::new(None),
            zoom: Cell::new(1.0),
            monitors: RefCell::new(Vec::new()),
            startup,
            stack,
            drawing,
            scrolled,
            status_label,
            tool_label,
            toolbar_zoom_label: zoom_label,
            status_zoom_label: zoom_label_status,
            recent_box,
            recent_section,
            mode_drop,
            monitor_drop,
            monitor_label,
            delay_spin,
            cursor_switch,
            capture_button,
            tool_buttons: RefCell::new(tool_buttons),
            save_button,
            save_as_button,
            copy_button,
            crop_button,
            resize_button,
            undo_button,
            redo_button,
            discard_button,
        });

        let this = Self { inner };
        this.connect_signals(&color_button, &stroke_spin, &zoom_out, &zoom_in, &zoom_fit);
        this.refresh_monitors();
        this.refresh_recent();
        this.update_editor_actions();
        let missing = capture::missing_tools();
        if !missing.is_empty() {
            this.set_status(&format!(
                "Missing capture tools: {}. Install them to capture screenshots.",
                missing.join(", ")
            ));
        }
        this
    }

    fn connect_signals(
        &self,
        color_button: &ColorDialogButton,
        stroke_spin: &SpinButton,
        zoom_out: &Button,
        zoom_in: &Button,
        zoom_fit: &Button,
    ) {
        let this = self.clone();
        self.inner
            .mode_drop
            .connect_selected_notify(move |_| this.on_mode_changed());
        let this = self.clone();
        self.inner.monitor_drop.connect_selected_notify(move |_| {
            let monitor = this.selected_monitor_name();
            this.inner.config.borrow_mut().monitor = monitor;
        });
        let this = self.clone();
        self.inner.delay_spin.connect_value_changed(move |spin| {
            this.inner.config.borrow_mut().capture_delay = spin.value() as u32;
        });
        let this = self.clone();
        self.inner.cursor_switch.connect_toggled(move |button| {
            this.inner.config.borrow_mut().show_cursor = button.is_active();
        });
        let this = self.clone();
        self.inner
            .capture_button
            .connect_clicked(move |_| this.capture_current_mode());

        for (tool, button) in self.inner.tool_buttons.borrow().iter() {
            let tool = *tool;
            let this = self.clone();
            button.connect_clicked(move |_| this.set_tool(tool));
        }

        let this = self.clone();
        color_button.connect_rgba_notify(move |button| {
            let rgba = button.rgba();
            if let Some(editor) = this.inner.editor.borrow_mut().as_mut() {
                editor.set_foreground_color([
                    rgba.red() as f64,
                    rgba.green() as f64,
                    rgba.blue() as f64,
                    rgba.alpha() as f64,
                ]);
            }
        });

        let this = self.clone();
        stroke_spin.connect_value_changed(move |spin| {
            if let Some(editor) = this.inner.editor.borrow_mut().as_mut() {
                editor.set_stroke_width(spin.value());
            }
        });

        let this = self.clone();
        self.inner.undo_button.connect_clicked(move |_| this.undo());
        let this = self.clone();
        self.inner.redo_button.connect_clicked(move |_| this.redo());
        let this = self.clone();
        self.inner
            .crop_button
            .connect_clicked(move |_| this.crop_dialog());
        let this = self.clone();
        self.inner
            .resize_button
            .connect_clicked(move |_| this.resize_dialog());
        let this = self.clone();
        self.inner
            .save_button
            .connect_clicked(move |_| this.save_quick());
        let this = self.clone();
        self.inner
            .save_as_button
            .connect_clicked(move |_| this.save_as());
        let this = self.clone();
        self.inner
            .copy_button
            .connect_clicked(move |_| this.copy_to_clipboard(true));
        let this = self.clone();
        self.inner
            .discard_button
            .connect_clicked(move |_| this.discard_editor());

        let this = self.clone();
        zoom_out.connect_clicked(move |_| this.zoom_out());
        let this = self.clone();
        zoom_in.connect_clicked(move |_| this.zoom_in());
        let this = self.clone();
        zoom_fit.connect_clicked(move |_| this.zoom_fit());

        // Drawing and pointer input.
        let this = self.clone();
        self.inner.drawing.set_draw_func(move |_, context, _, _| {
            if let Some(editor) = this.inner.editor.borrow().as_ref() {
                editor.render(context, this.inner.zoom.get());
            }
        });

        let click = GestureClick::new();
        let this = self.clone();
        click.connect_pressed(move |_, _, x, y| this.canvas_clicked(x, y));
        self.inner.drawing.add_controller(click);

        let drag = GestureDrag::new();
        let this = self.clone();
        drag.connect_drag_begin(move |_, x, y| this.canvas_drag_begin(x, y));
        let this = self.clone();
        drag.connect_drag_update(move |_, x, y| this.canvas_drag_update(x, y));
        let this = self.clone();
        drag.connect_drag_end(move |_, x, y| this.canvas_drag_end(x, y));
        self.inner.drawing.add_controller(drag);

        let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let this = self.clone();
        scroll.connect_scroll(move |_, _, delta_y| {
            if delta_y < 0.0 {
                this.zoom_in();
            } else if delta_y > 0.0 {
                this.zoom_out();
            }
            glib::Propagation::Stop
        });
        self.inner.drawing.add_controller(scroll);

        let keys = EventControllerKey::new();
        let this = self.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape && this.inner.editor.borrow().is_some() {
                this.discard_editor();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.inner.window.add_controller(keys);

        let this = self.clone();
        self.inner.window.connect_close_request(move |window| {
            {
                let config = this.inner.config.borrow();
                let _ = config.save();
            }
            if this.editor_dirty() {
                let window = window.clone();
                let window_for_close = window.clone();
                let this_for_discard = this.clone();
                dialogs::confirm(
                    window.upcast_ref::<gtk4::Window>(),
                    "Discard this screenshot?",
                    "The screenshot has unsaved annotations or edits. Closing now discards them.",
                    "Discard",
                    move || {
                        this_for_discard.inner.editor.borrow_mut().take();
                        window_for_close.close();
                    },
                );
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }

    /// Apply command-line startup behavior.
    pub fn start(&self) {
        if !self.inner.startup.files.is_empty() {
            self.inner.window.present();
            let path = self.inner.startup.files[0].clone();
            self.load_file(&path);
            return;
        }
        if let Some(mode) = self.inner.startup.capture {
            if let Some(delay) = self.inner.startup.delay {
                self.inner.config.borrow_mut().capture_delay = delay;
                self.inner.delay_spin.set_value(delay as f64);
            }
            if let Some(monitor) = &self.inner.startup.monitor {
                self.inner.config.borrow_mut().monitor = Some(monitor.clone());
            }
            if self.inner.startup.clipboard {
                self.inner.config.borrow_mut().auto_copy_clipboard = true;
            }
            if mode == CaptureMode::SelectWindow {
                self.inner.window.present();
                self.choose_window();
            } else {
                self.start_capture(mode);
            }
            return;
        }
        self.inner.window.present();
    }

    /// Present the window.
    pub fn present(&self) {
        self.inner.window.present();
    }

    /// Capture every output.
    pub fn capture_fullscreen(&self) {
        self.start_capture(CaptureMode::Fullscreen);
    }

    /// Capture an interactive region.
    pub fn capture_region(&self) {
        self.start_capture(CaptureMode::Region);
    }

    /// Capture the previously focused window.
    pub fn capture_active_window(&self) {
        self.start_capture(CaptureMode::ActiveWindow);
    }

    /// Capture the selected monitor.
    pub fn capture_monitor(&self) {
        self.start_capture(CaptureMode::Monitor);
    }

    /// Capture every monitor.
    pub fn capture_all_monitors(&self) {
        self.start_capture(CaptureMode::AllMonitors);
    }

    /// Show the window chooser and capture the chosen client.
    pub fn capture_selected_window(&self) {
        self.choose_window();
    }

    /// Open the preferences dialog.
    pub fn show_preferences(&self) {
        let config = self.inner.config.borrow().clone();
        let this = self.clone();
        dialogs::preferences(&self.inner.window, &config, move |updated| {
            {
                let mut config = this.inner.config.borrow_mut();
                *config = updated;
                let _ = config.save();
            }
            this.sync_controls();
            this.refresh_recent();
            this.set_status("Preferences saved");
        });
    }

    /// Show the shortcut reference.
    pub fn show_shortcuts(&self) {
        dialogs::info(
            &self.inner.window,
            "Keyboard Shortcuts",
            "Print — open LEOS Screenshot\n\
             Shift+Print — capture a region\n\
             Alt+Print — capture the active window\n\
             Ctrl+Print — capture the full screen\n\
             Ctrl+S — save\n\
             Ctrl+Shift+S — save as\n\
             Ctrl+C — copy image\n\
             Ctrl+Z — undo\n\
             Ctrl+Shift+Z — redo\n\
             Ctrl++ / Ctrl+- — zoom\n\
             Esc — discard the current screenshot",
        );
    }

    /// Show the about dialog.
    pub fn show_about(&self) {
        let about = gtk4::AboutDialog::builder()
            .program_name("LEOS Screenshot")
            .version(env!("CARGO_PKG_VERSION"))
            .comments("Native Wayland screenshot capture and annotation for Mark Linux.")
            .license_type(gtk4::License::MitX11)
            .authors(["Mark Linux contributors"])
            .modal(true)
            .transient_for(&self.inner.window)
            .build();
        about.present();
    }

    /// Undo the last editor action.
    pub fn undo(&self) {
        let changed = self
            .inner
            .editor
            .borrow_mut()
            .as_mut()
            .map(Editor::undo)
            .unwrap_or(false);
        if changed {
            self.after_edit();
        }
    }

    /// Redo the last undone editor action.
    pub fn redo(&self) {
        let changed = self
            .inner
            .editor
            .borrow_mut()
            .as_mut()
            .map(Editor::redo)
            .unwrap_or(false);
        if changed {
            self.after_edit();
        }
    }

    /// Copy the flattened screenshot to the Wayland clipboard.
    pub fn copy_to_clipboard(&self, announce: bool) {
        let png = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => match editor.export(OutputFormat::Png, 100) {
                    Ok(png) => png,
                    Err(error) => {
                        self.set_status(&format!("Clipboard export failed: {error}"));
                        return;
                    }
                },
                None => return,
            }
        };
        let bytes = glib::Bytes::from(png.as_slice());
        let texture = match gdk::Texture::from_bytes(&bytes) {
            Ok(texture) => texture,
            Err(error) => {
                self.set_status(&format!("Clipboard texture failed: {error}"));
                return;
            }
        };
        let Some(display) = gdk::Display::default() else {
            self.set_status("No display is available for the clipboard");
            return;
        };
        display.clipboard().set_texture(&texture);
        if announce {
            self.set_status("Screenshot copied to the clipboard");
            self.notify("Screenshot copied", "The image is on the clipboard.");
        }
    }

    /// Save using the configured folder, format, and filename pattern.
    pub fn save_quick(&self) {
        let config = self.inner.config.borrow().clone();
        let format = config.default_format;
        let data = {
            let editor = self.inner.editor.borrow();
            let Some(editor) = editor.as_ref() else {
                return;
            };
            match editor.export(format, config.quality(format)) {
                Ok(data) => data,
                Err(error) => {
                    self.set_status(&format!("Export failed: {error}"));
                    return;
                }
            }
        };
        if let Err(error) = config.ensure_save_directory() {
            dialogs::error(
                &self.inner.window,
                "Could not create the screenshot folder",
                &format!("{}\n\n{error}", config.save_directory.display()),
            );
            return;
        }
        let path = config.unique_path(format);
        if let Err(error) = std::fs::write(&path, data) {
            dialogs::error(
                &self.inner.window,
                "Could not save the screenshot",
                &format!("{}\n\n{error}", path.display()),
            );
            return;
        }
        self.after_save(path);
    }

    /// Save with a file chooser.
    pub fn save_as(&self) {
        let config = self.inner.config.borrow().clone();
        let _ = config.ensure_save_directory();
        let dialog = FileDialog::new();
        dialog.set_title("Save Screenshot As");
        dialog.set_initial_folder(Some(&gio::File::for_path(&config.save_directory)));
        dialog.set_initial_name(Some(&config.generate_filename(config.default_format)));
        dialog.set_accept_label(Some("Save"));

        let filters = gio::ListStore::new::<FileFilter>();
        for format in OutputFormat::all() {
            let filter = FileFilter::new();
            filter.set_name(Some(format.label()));
            filter.add_pattern(&format!("*.{}", format.extension()));
            filters.append(&filter);
        }
        dialog.set_filters(Some(&filters));
        if let Some(object) = filters.item(0) {
            if let Ok(filter) = object.downcast::<FileFilter>() {
                dialog.set_default_filter(Some(&filter));
            }
        }

        let this = self.clone();
        dialog.save(
            Some(&self.inner.window),
            None::<&gio::Cancellable>,
            move |result| {
                let Ok(file) = result else {
                    return;
                };
                let Some(path) = file.path() else {
                    this.set_status("The selected location has no local path");
                    return;
                };
                let format = OutputFormat::from_path(&path).unwrap_or(config.default_format);
                let path = match OutputFormat::from_path(&path) {
                    Some(_) => path,
                    None => path.with_extension(format.extension()),
                };
                let data = {
                    let editor = this.inner.editor.borrow();
                    let Some(editor) = editor.as_ref() else {
                        return;
                    };
                    match editor.export(format, config.quality(format)) {
                        Ok(data) => data,
                        Err(error) => {
                            this.set_status(&format!("Export failed: {error}"));
                            return;
                        }
                    }
                };
                if let Err(error) = std::fs::write(&path, data) {
                    dialogs::error(
                        &this.inner.window,
                        "Could not save the screenshot",
                        &format!("{}\n\n{error}", path.display()),
                    );
                    return;
                }
                this.after_save(path);
            },
        );
    }

    /// Open the crop dialog using the current selection.
    pub fn crop_dialog(&self) {
        let (width, height, selection) = {
            let editor = self.inner.editor.borrow();
            let Some(editor) = editor.as_ref() else {
                return;
            };
            (editor.width(), editor.height(), editor.selection())
        };
        let this = self.clone();
        dialogs::crop(
            &self.inner.window,
            width,
            height,
            selection,
            move |x, y, width, height| {
                let changed = this
                    .inner
                    .editor
                    .borrow_mut()
                    .as_mut()
                    .map(|editor| editor.crop(x, y, width, height))
                    .unwrap_or(false);
                if changed {
                    this.sync_canvas();
                    this.after_edit();
                    this.set_status("Screenshot cropped");
                }
            },
        );
    }

    /// Open the resize dialog.
    pub fn resize_dialog(&self) {
        let (width, height) = {
            let editor = self.inner.editor.borrow();
            let Some(editor) = editor.as_ref() else {
                return;
            };
            (editor.width(), editor.height())
        };
        let this = self.clone();
        dialogs::resize(&self.inner.window, width, height, move |width, height| {
            let changed = this
                .inner
                .editor
                .borrow_mut()
                .as_mut()
                .map(|editor| editor.resize(width, height))
                .unwrap_or(false);
            if changed {
                this.sync_canvas();
                this.after_edit();
                this.set_status("Screenshot resized");
            }
        });
    }

    /// Discard the current screenshot after confirmation.
    pub fn discard_editor(&self) {
        if self.inner.editor.borrow().is_none() {
            return;
        }
        if !self.editor_dirty() {
            self.reset_editor();
            return;
        }
        let this = self.clone();
        dialogs::confirm(
            &self.inner.window,
            "Discard this screenshot?",
            "Any annotations and unsaved changes will be lost.",
            "Discard",
            move || this.reset_editor(),
        );
    }

    /// Open an image file in the editor.
    pub fn open_image(&self, path: &Path) {
        if self.editor_dirty() {
            let path = path.to_path_buf();
            let this = self.clone();
            dialogs::confirm(
                &self.inner.window,
                "Discard the current screenshot?",
                "Opening another image will discard unsaved annotations.",
                "Open",
                move || this.load_file(&path),
            );
        } else {
            self.load_file(path);
        }
    }

    fn load_file(&self, path: &Path) {
        let data = match std::fs::read(path) {
            Ok(data) => data,
            Err(error) => {
                dialogs::error(
                    &self.inner.window,
                    "Could not open the image",
                    &format!("{}\n\n{error}", path.display()),
                );
                return;
            }
        };
        match Editor::new(&data) {
            Ok(editor) => {
                self.set_editor(editor);
                self.set_status(&format!("Opened {}", path.display()));
            }
            Err(error) => dialogs::error(
                &self.inner.window,
                "Could not decode the image",
                &format!("{}\n\n{error}", path.display()),
            ),
        }
    }

    fn set_editor(&self, editor: Editor) {
        *self.inner.editor.borrow_mut() = Some(editor);
        self.inner.zoom.set(1.0);
        self.inner.stack.set_visible_child_name("editor");
        self.sync_canvas();
        self.update_editor_actions();
        // Fit after GTK has allocated the scrolled window; before that its
        // size is zero and fitting would shrink the image to the minimum.
        let this = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(180), move || this.zoom_fit());
    }

    fn reset_editor(&self) {
        self.inner.editor.borrow_mut().take();
        self.inner.zoom.set(1.0);
        self.inner.stack.set_visible_child_name("welcome");
        self.inner.toolbar_zoom_label.set_text("100%");
        self.inner.status_zoom_label.set_text("100%");
        self.update_editor_actions();
        self.set_status("Ready");
    }

    fn after_edit(&self) {
        self.inner.drawing.queue_draw();
        let label = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => format!(
                    "Tool: {}  •  {} annotations",
                    editor.tool().label(),
                    editor.annotation_count()
                ),
                None => "Tool: Select".to_string(),
            }
        };
        self.inner.tool_label.set_text(&label);
        self.update_editor_actions();
    }

    fn after_save(&self, path: PathBuf) {
        if let Some(editor) = self.inner.editor.borrow_mut().as_mut() {
            editor.mark_clean();
        }
        {
            let mut config = self.inner.config.borrow_mut();
            config.add_recent(path.clone());
            let _ = config.save();
        }
        self.refresh_recent();
        self.update_editor_actions();
        self.set_status(&format!("Saved {}", path.display()));
        self.notify("Screenshot saved", &path.to_string_lossy());
    }

    fn editor_dirty(&self) -> bool {
        self.inner
            .editor
            .borrow()
            .as_ref()
            .map(Editor::is_dirty)
            .unwrap_or(false)
    }

    fn current_mode(&self) -> CaptureMode {
        CaptureMode::all()
            .get(self.inner.mode_drop.selected() as usize)
            .copied()
            .unwrap_or(CaptureMode::Fullscreen)
    }

    fn on_mode_changed(&self) {
        let mode = self.current_mode();
        let monitor_mode = mode == CaptureMode::Monitor;
        self.inner.monitor_drop.set_sensitive(monitor_mode);
        self.inner.monitor_label.set_sensitive(monitor_mode);
        if monitor_mode {
            self.refresh_monitors();
        }
        self.set_status(&format!("{} mode selected", mode.label()));
    }

    fn capture_current_mode(&self) {
        match self.current_mode() {
            CaptureMode::SelectWindow => self.choose_window(),
            mode => self.start_capture(mode),
        }
    }

    fn start_capture(&self, mode: CaptureMode) {
        if mode == CaptureMode::Monitor {
            self.refresh_monitors();
            if self.selected_monitor_name().is_none() {
                dialogs::error(
                    &self.inner.window,
                    "No monitor is available",
                    "hyprctl did not report any monitors. Check the Hyprland session and try again.",
                );
                return;
            }
        }
        let monitor = if mode == CaptureMode::Monitor {
            self.selected_monitor_name()
        } else {
            None
        };
        self.start_capture_with(mode, monitor, None);
    }

    fn start_capture_with(
        &self,
        mode: CaptureMode,
        monitor: Option<String>,
        window: Option<WindowInfo>,
    ) {
        self.inner.window.set_visible(false);
        let delay = self.inner.config.borrow().capture_delay;
        let this = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(220), move || {
            if delay > 0 {
                let this_for_capture = this.clone();
                this.show_countdown(delay, move || {
                    this_for_capture.perform_capture(mode, monitor, window);
                });
            } else {
                this.perform_capture(mode, monitor, window);
            }
        });
    }

    fn perform_capture(
        &self,
        mode: CaptureMode,
        monitor: Option<String>,
        window: Option<WindowInfo>,
    ) {
        let cursor = self.inner.config.borrow().show_cursor;
        match capture::capture(mode, monitor.as_deref(), window.as_ref(), cursor) {
            Ok(result) => {
                self.inner.window.present();
                match Editor::new(&result.png) {
                    Ok(editor) => {
                        self.set_editor(editor);
                        self.set_status(&format!(
                            "Captured {} ({} x {})",
                            result.description, result.width, result.height
                        ));
                        if self.inner.config.borrow().auto_copy_clipboard {
                            self.copy_to_clipboard(false);
                        }
                        self.notify(
                            "Screenshot captured",
                            &format!(
                                "{} — {} x {}",
                                result.description, result.width, result.height
                            ),
                        );
                    }
                    Err(error) => dialogs::error(
                        &self.inner.window,
                        "The captured image could not be decoded",
                        &error.to_string(),
                    ),
                }
            }
            Err(CaptureError::Cancelled) => {
                self.inner.window.present();
                self.set_status("Capture cancelled");
            }
            Err(error) => {
                self.inner.window.present();
                dialogs::error(
                    &self.inner.window,
                    "Screenshot capture failed",
                    &error.to_string(),
                );
                self.set_status(&format!("Capture failed: {error}"));
            }
        }
    }

    fn choose_window(&self) {
        match capture::list_windows() {
            Ok(windows) if windows.is_empty() => dialogs::error(
                &self.inner.window,
                "No windows found",
                "hyprctl did not report any capturable client windows.",
            ),
            Ok(windows) => {
                let this = self.clone();
                dialogs::choose_window(&self.inner.window, windows, move |info| {
                    this.start_capture_with(CaptureMode::SelectWindow, None, Some(info));
                });
            }
            Err(error) => dialogs::error(
                &self.inner.window,
                "Could not list windows",
                &error.to_string(),
            ),
        }
    }

    fn show_countdown(&self, seconds: u32, action: impl FnOnce() + 'static) {
        let overlay = gtk4::Window::builder()
            .application(&self.inner.app)
            .transient_for(&self.inner.window)
            .decorated(false)
            .build();
        overlay.fullscreen();
        overlay.add_css_class("leos-countdown-window");
        let label = Label::new(Some(&seconds.max(1).to_string()));
        label.add_css_class("leos-countdown");
        overlay.set_child(Some(&label));
        overlay.present();

        let remaining = Cell::new(seconds.max(1));
        let action: RefCell<Option<std::boxed::Box<dyn FnOnce()>>> =
            RefCell::new(Some(std::boxed::Box::new(action)));
        let overlay_for_timeout = overlay.clone();
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let current = remaining.get();
            if current <= 1 {
                overlay_for_timeout.close();
                if let Some(action) = action.borrow_mut().take() {
                    action();
                }
                glib::ControlFlow::Break
            } else {
                remaining.set(current - 1);
                label.set_text(&(current - 1).to_string());
                glib::ControlFlow::Continue
            }
        });
    }

    fn canvas_clicked(&self, widget_x: f64, widget_y: f64) {
        let (x, y) = self.image_coordinates(widget_x, widget_y);
        let tool = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => editor.tool(),
                None => return,
            }
        };
        match tool {
            Tool::Text => self.show_text_dialog(x, y),
            Tool::Eraser => {
                let changed = self
                    .inner
                    .editor
                    .borrow_mut()
                    .as_mut()
                    .map(|editor| editor.erase_at(x, y))
                    .unwrap_or(false);
                if changed {
                    self.after_edit();
                    self.set_status("Annotation erased");
                }
            }
            _ => {}
        }
    }

    fn show_text_dialog(&self, x: f64, y: f64) {
        let font_size = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => editor.font_size(),
                None => return,
            }
        };
        let this = self.clone();
        dialogs::text_entry(&self.inner.window, font_size, move |text, size| {
            let added = {
                let mut editor = this.inner.editor.borrow_mut();
                match editor.as_mut() {
                    Some(editor) => {
                        editor.set_font_size(size);
                        editor.add_text(x, y, &text)
                    }
                    None => false,
                }
            };
            if added {
                this.after_edit();
                this.set_status("Text annotation added");
            }
        });
    }

    fn canvas_drag_begin(&self, widget_x: f64, widget_y: f64) {
        let (x, y) = self.image_coordinates(widget_x, widget_y);
        if let Some(editor) = self.inner.editor.borrow_mut().as_mut() {
            if !matches!(editor.tool(), Tool::Text | Tool::Eraser) {
                editor.begin(x, y);
            }
        }
    }

    fn canvas_drag_update(&self, widget_x: f64, widget_y: f64) {
        let (x, y) = self.image_coordinates(widget_x, widget_y);
        if let Some(editor) = self.inner.editor.borrow_mut().as_mut() {
            editor.drag(x, y);
        }
        self.inner.drawing.queue_draw();
    }

    fn canvas_drag_end(&self, widget_x: f64, widget_y: f64) {
        let (x, y) = self.image_coordinates(widget_x, widget_y);
        if let Some(editor) = self.inner.editor.borrow_mut().as_mut() {
            editor.end(x, y);
        }
        self.after_edit();
    }

    fn image_coordinates(&self, widget_x: f64, widget_y: f64) -> (f64, f64) {
        let zoom = self.inner.zoom.get().max(ZOOM_MIN);
        (widget_x / zoom, widget_y / zoom)
    }

    fn set_tool(&self, tool: Tool) {
        if let Some(editor) = self.inner.editor.borrow_mut().as_mut() {
            editor.cancel_pending();
            editor.set_tool(tool);
        }
        for (candidate, button) in self.inner.tool_buttons.borrow().iter() {
            button.set_active(*candidate == tool);
        }
        self.inner
            .tool_label
            .set_text(&format!("Tool: {}", tool.label()));
        self.set_status(&format!("{} tool selected", tool.label()));
        self.inner.drawing.queue_draw();
    }

    fn sync_canvas(&self) {
        let (width, height, zoom) = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => (editor.width(), editor.height(), self.inner.zoom.get()),
                None => return,
            }
        };
        let scaled_width = (width as f64 * zoom).round().max(1.0) as i32;
        let scaled_height = (height as f64 * zoom).round().max(1.0) as i32;
        self.inner.drawing.set_content_width(scaled_width);
        self.inner.drawing.set_content_height(scaled_height);
        self.inner
            .toolbar_zoom_label
            .set_text(&format!("{}%", (zoom * 100.0).round() as i32));
        self.inner
            .status_zoom_label
            .set_text(&format!("{}%", (zoom * 100.0).round() as i32));
        self.inner.drawing.queue_draw();
    }

    pub fn zoom_in(&self) {
        let zoom = (self.inner.zoom.get() * 1.25).clamp(ZOOM_MIN, ZOOM_MAX);
        self.inner.zoom.set(zoom);
        self.sync_canvas();
    }

    pub fn zoom_out(&self) {
        let zoom = (self.inner.zoom.get() / 1.25).clamp(ZOOM_MIN, ZOOM_MAX);
        self.inner.zoom.set(zoom);
        self.sync_canvas();
    }

    pub fn zoom_fit(&self) {
        let (width, height) = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => (editor.width() as f64, editor.height() as f64),
                None => return,
            }
        };
        let available_width = self.inner.scrolled.width();
        let available_height = self.inner.scrolled.height();
        if available_width < 200 || available_height < 200 {
            // Not allocated yet; keep 100% instead of collapsing to ZOOM_MIN.
            return;
        }
        let available_width = (available_width - 24).max(120) as f64;
        let available_height = (available_height - 24).max(120) as f64;
        let zoom = (available_width / width)
            .min(available_height / height)
            .clamp(ZOOM_MIN, 4.0);
        self.inner.zoom.set(zoom);
        self.sync_canvas();
    }

    fn update_editor_actions(&self) {
        let (has_editor, can_undo, can_redo) = {
            let editor = self.inner.editor.borrow();
            match editor.as_ref() {
                Some(editor) => (true, editor.can_undo(), editor.can_redo()),
                None => (false, false, false),
            }
        };
        for button in [
            &self.inner.save_button,
            &self.inner.save_as_button,
            &self.inner.copy_button,
            &self.inner.crop_button,
            &self.inner.resize_button,
            &self.inner.discard_button,
        ] {
            button.set_sensitive(has_editor);
        }
        self.inner.undo_button.set_sensitive(can_undo);
        self.inner.redo_button.set_sensitive(can_redo);
    }

    fn refresh_monitors(&self) {
        match capture::list_monitors() {
            Ok(monitors) => {
                let labels: Vec<String> = monitors.iter().map(Monitor::display_label).collect();
                let references: Vec<&str> = labels.iter().map(String::as_str).collect();
                if references.is_empty() {
                    self.inner
                        .monitor_drop
                        .set_model(Some(&StringList::new(&["No monitors"])));
                } else {
                    self.inner
                        .monitor_drop
                        .set_model(Some(&StringList::new(&references)));
                }
                let selected = self
                    .inner
                    .config
                    .borrow()
                    .monitor
                    .as_deref()
                    .and_then(|name| monitors.iter().position(|monitor| monitor.name == name))
                    .or_else(|| monitors.iter().position(|monitor| monitor.focused))
                    .unwrap_or(0);
                self.inner.monitor_drop.set_selected(selected as u32);
                *self.inner.monitors.borrow_mut() = monitors;
            }
            Err(error) => {
                self.inner
                    .monitor_drop
                    .set_model(Some(&StringList::new(&["No monitors"])));
                self.inner.monitors.borrow_mut().clear();
                if self.current_mode() == CaptureMode::Monitor {
                    self.set_status(&format!("Could not list monitors: {error}"));
                }
            }
        }
    }

    fn selected_monitor_name(&self) -> Option<String> {
        let monitors = self.inner.monitors.borrow();
        monitors
            .get(self.inner.monitor_drop.selected() as usize)
            .map(|monitor| monitor.name.clone())
    }

    fn refresh_recent(&self) {
        while let Some(child) = self.inner.recent_box.first_child() {
            self.inner.recent_box.remove(&child);
        }
        let recent = self.inner.config.borrow().existing_recent();
        let has_recent = !recent.is_empty();
        self.inner.recent_section.set_visible(has_recent);
        for path in recent.into_iter().take(8) {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let button = Button::with_label(&name);
            button.add_css_class("flat");
            button.set_halign(gtk4::Align::Start);
            button.set_tooltip_text(Some(&path.to_string_lossy()));
            let this = self.clone();
            button.connect_clicked(move |_| this.open_image(&path));
            self.inner.recent_box.append(&button);
        }
        if has_recent {
            let clear = Button::with_label("Clear recent list");
            clear.add_css_class("flat");
            clear.set_halign(gtk4::Align::Start);
            let this = self.clone();
            clear.connect_clicked(move |_| {
                {
                    let mut config = this.inner.config.borrow_mut();
                    config.recent.clear();
                    let _ = config.save();
                }
                this.refresh_recent();
            });
            self.inner.recent_box.append(&clear);
        }
    }

    fn sync_controls(&self) {
        let (delay, cursor) = {
            let config = self.inner.config.borrow();
            (config.capture_delay, config.show_cursor)
        };
        self.inner.delay_spin.set_value(delay as f64);
        self.inner.cursor_switch.set_active(cursor);
    }

    fn set_status(&self, message: &str) {
        self.inner.status_label.set_text(message);
    }

    fn notify(&self, summary: &str, body: &str) {
        if !self.inner.config.borrow().notifications {
            return;
        }
        let _ = std::process::Command::new("notify-send")
            .args([
                "-a",
                "LEOS Screenshot",
                "-i",
                "camera-photo-symbolic",
                summary,
                body,
            ])
            .status();
    }
}

fn install_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = CssProvider::new();
    provider.load_from_data(
        "window.leos-countdown-window { background-color: rgba(0, 0, 0, 0.62); }\n\
         label.leos-countdown { font-size: 180px; font-weight: 800; color: #b8f36a; }\n\
         drawingarea { background-color: #161616; }",
    );
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
