//! Modal dialogs used by the LEOS Screenshot window.

use gtk4::prelude::*;
use gtk4::{
    Adjustment, AlertDialog, Box, Button, DropDown, Entry, FileDialog, Label, ListBox, ListBoxRow,
    Orientation, ScrolledWindow, SpinButton, Switch, Window,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::capture::WindowInfo;
use crate::config::{OutputFormat, ScreenshotConfig};

fn dialog(parent: &impl IsA<Window>, title: &str, width: i32) -> (Window, Box) {
    let parent = parent.upcast_ref::<Window>();
    let window = Window::builder()
        .title(title)
        .modal(true)
        .transient_for(parent)
        .default_width(width)
        .resizable(false)
        .build();
    window.set_destroy_with_parent(true);
    window.add_css_class(leos_design::WINDOW_CLASS);

    let root = Box::new(Orientation::Vertical, 12);
    root.add_css_class(leos_design::ROOT_CLASS);
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(16);
    root.set_margin_end(16);
    window.set_child(Some(&root));
    (window, root)
}

fn row(label: &str, widget: &impl IsA<gtk4::Widget>) -> Box {
    let row = Box::new(Orientation::Horizontal, 12);
    let caption = Label::builder()
        .label(label)
        .xalign(0.0)
        .width_chars(18)
        .build();
    row.append(&caption);
    widget.set_hexpand(true);
    row.append(widget);
    row
}

fn button_row(cancel: &Button, accept: &Button) -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_halign(gtk4::Align::End);
    row.set_margin_top(8);
    row.append(cancel);
    row.append(accept);
    row
}

fn cancel_button() -> Button {
    Button::with_label("Cancel")
}

fn accept_button(label: &str) -> Button {
    let button = Button::with_label(label);
    button.add_css_class("suggested-action");
    button
}

fn integer_spin(value: i32, minimum: i32, maximum: i32) -> SpinButton {
    SpinButton::new(
        Some(&Adjustment::new(
            value as f64,
            minimum as f64,
            maximum as f64,
            1.0,
            10.0,
            0.0,
        )),
        1.0,
        0,
    )
}

/// Prompt for annotation text and font size.
pub fn text_entry(
    parent: &impl IsA<Window>,
    initial_font: f64,
    on_accept: impl Fn(String, f64) + 'static,
) {
    let (window, root) = dialog(parent, "Add Text", 420);
    let heading = Label::builder()
        .label("Annotation text")
        .xalign(0.0)
        .css_classes(["leos-h3"])
        .build();
    root.append(&heading);

    let entry = Entry::builder()
        .placeholder_text("Type the text to place on the screenshot")
        .activates_default(true)
        .build();
    root.append(&entry);

    let font_spin = SpinButton::new(
        Some(&Adjustment::new(initial_font, 8.0, 144.0, 1.0, 8.0, 0.0)),
        1.0,
        0,
    );
    root.append(&row("Font size", &font_spin));

    let cancel = cancel_button();
    let accept = accept_button("Insert");
    root.append(&button_row(&cancel, &accept));

    let window_for_cancel = window.clone();
    cancel.connect_clicked(move |_| window_for_cancel.close());

    let window_for_accept = window.clone();
    let entry_for_accept = entry.clone();
    accept.connect_clicked(move |_| {
        let text = entry_for_accept.text().to_string();
        if text.trim().is_empty() {
            entry_for_accept.add_css_class("error");
            return;
        }
        entry_for_accept.remove_css_class("error");
        on_accept(text, font_spin.value());
        window_for_accept.close();
    });

    window.present();
    entry.grab_focus();
}

/// Prompt for a crop rectangle.
pub fn crop(
    parent: &impl IsA<Window>,
    image_width: u32,
    image_height: u32,
    initial: Option<(u32, u32, u32, u32)>,
    on_accept: impl Fn(u32, u32, u32, u32) + 'static,
) {
    let (window, root) = dialog(parent, "Crop Screenshot", 440);
    let (x, y, width, height) = initial.unwrap_or((0, 0, image_width.max(1), image_height.max(1)));

    let x_spin = integer_spin(x as i32, 0, image_width.saturating_sub(1) as i32);
    let y_spin = integer_spin(y as i32, 0, image_height.saturating_sub(1) as i32);
    let width_spin = integer_spin(width as i32, 1, image_width as i32);
    let height_spin = integer_spin(height as i32, 1, image_height as i32);

    root.append(&row("Left (px)", &x_spin));
    root.append(&row("Top (px)", &y_spin));
    root.append(&row("Width (px)", &width_spin));
    root.append(&row("Height (px)", &height_spin));

    let hint = Label::builder()
        .label(format!(
            "The current image is {} x {} pixels.",
            image_width, image_height
        ))
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    root.append(&hint);

    let cancel = cancel_button();
    let accept = accept_button("Crop");
    root.append(&button_row(&cancel, &accept));

    let window_for_cancel = window.clone();
    cancel.connect_clicked(move |_| window_for_cancel.close());

    let window_for_accept = window.clone();
    accept.connect_clicked(move |_| {
        let x = x_spin.value().max(0.0) as u32;
        let y = y_spin.value().max(0.0) as u32;
        let width = width_spin.value().max(1.0) as u32;
        let height = height_spin.value().max(1.0) as u32;
        on_accept(x, y, width, height);
        window_for_accept.close();
    });

    window.present();
}

/// Prompt for a target size.
pub fn resize(
    parent: &impl IsA<Window>,
    image_width: u32,
    image_height: u32,
    on_accept: impl Fn(u32, u32) + 'static,
) {
    let (window, root) = dialog(parent, "Resize Screenshot", 440);
    let width_spin = integer_spin(image_width as i32, 1, 16384);
    let height_spin = integer_spin(image_height as i32, 1, 16384);
    root.append(&row("Width (px)", &width_spin));
    root.append(&row("Height (px)", &height_spin));

    let lock = Switch::new();
    lock.set_active(true);
    root.append(&row("Keep aspect ratio", &lock));

    let updating = Rc::new(Cell::new(false));
    let original_width = image_width.max(1) as f64;
    let original_height = image_height.max(1) as f64;

    let updating_for_width = updating.clone();
    let height_for_width = height_spin.clone();
    let lock_for_width = lock.clone();
    width_spin.connect_value_changed(move |spin| {
        if !lock_for_width.is_active() || updating_for_width.get() {
            return;
        }
        updating_for_width.set(true);
        let height = (spin.value() * original_height / original_width)
            .round()
            .max(1.0);
        height_for_width.set_value(height.min(16384.0));
        updating_for_width.set(false);
    });

    let updating_for_height = updating;
    let width_for_height = width_spin.clone();
    let lock_for_height = lock.clone();
    height_spin.connect_value_changed(move |spin| {
        if !lock_for_height.is_active() || updating_for_height.get() {
            return;
        }
        updating_for_height.set(true);
        let width = (spin.value() * original_width / original_height)
            .round()
            .max(1.0);
        width_for_height.set_value(width.min(16384.0));
        updating_for_height.set(false);
    });

    let cancel = cancel_button();
    let accept = accept_button("Resize");
    root.append(&button_row(&cancel, &accept));

    let window_for_cancel = window.clone();
    cancel.connect_clicked(move |_| window_for_cancel.close());

    let window_for_accept = window.clone();
    accept.connect_clicked(move |_| {
        on_accept(
            width_spin.value().max(1.0) as u32,
            height_spin.value().max(1.0) as u32,
        );
        window_for_accept.close();
    });

    window.present();
}

/// Edit and persist screenshot preferences.
pub fn preferences(
    parent: &impl IsA<Window>,
    config: &ScreenshotConfig,
    on_save: impl Fn(ScreenshotConfig) + 'static,
) {
    let (window, root) = dialog(parent, "Screenshot Preferences", 520);

    let directory_entry = Entry::builder()
        .text(config.save_directory.to_string_lossy().as_ref())
        .hexpand(true)
        .build();
    let browse = Button::with_label("Browse...");
    let directory_row = Box::new(Orientation::Horizontal, 8);
    directory_entry.set_hexpand(true);
    directory_row.append(&directory_entry);
    directory_row.append(&browse);
    root.append(&row("Save folder", &directory_row));

    let pattern_entry = Entry::builder().text(&config.filename_pattern).build();
    root.append(&row("Filename pattern", &pattern_entry));
    let pattern_hint = Label::builder()
        .label("Uses chrono strftime tokens, e.g. Screenshot_%Y-%m-%d_%H-%M-%S")
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    root.append(&pattern_hint);

    let format_drop = DropDown::from_strings(&["PNG", "JPEG", "WebP"]);
    format_drop.set_selected(match config.default_format {
        OutputFormat::Png => 0,
        OutputFormat::Jpeg => 1,
        OutputFormat::Webp => 2,
    });
    root.append(&row("Default format", &format_drop));

    let jpeg_quality = integer_spin(config.jpeg_quality as i32, 1, 100);
    let webp_quality = integer_spin(config.webp_quality as i32, 1, 100);
    root.append(&row("JPEG quality", &jpeg_quality));
    root.append(&row("WebP quality", &webp_quality));

    let delay_spin = integer_spin(config.capture_delay as i32, 0, 30);
    root.append(&row("Capture delay (s)", &delay_spin));

    let cursor_switch = Switch::new();
    cursor_switch.set_active(config.show_cursor);
    root.append(&row("Include cursor", &cursor_switch));

    let clipboard_switch = Switch::new();
    clipboard_switch.set_active(config.auto_copy_clipboard);
    root.append(&row("Copy after capture", &clipboard_switch));

    let notification_switch = Switch::new();
    notification_switch.set_active(config.notifications);
    root.append(&row("Show notifications", &notification_switch));

    let cancel = cancel_button();
    let accept = accept_button("Save");
    root.append(&button_row(&cancel, &accept));

    let window_for_browse = window.clone();
    let directory_for_browse = directory_entry.clone();
    browse.connect_clicked(move |_| {
        let dialog = FileDialog::new();
        dialog.set_title("Choose Screenshot Folder");
        let entry = directory_for_browse.clone();
        dialog.select_folder(
            Some(&window_for_browse),
            None::<&gtk4::gio::Cancellable>,
            move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        entry.set_text(&path.to_string_lossy());
                    }
                }
            },
        );
    });

    let window_for_cancel = window.clone();
    cancel.connect_clicked(move |_| window_for_cancel.close());

    let original = config.clone();
    let window_for_accept = window.clone();
    accept.connect_clicked(move |_| {
        let directory = PathBuf::from(directory_entry.text().as_str());
        if directory.as_os_str().is_empty() {
            directory_entry.add_css_class("error");
            return;
        }
        let mut updated = original.clone();
        updated.save_directory = directory;
        let pattern = pattern_entry.text().to_string();
        updated.filename_pattern = if pattern.trim().is_empty() {
            "Screenshot_%Y-%m-%d_%H-%M-%S".to_string()
        } else {
            pattern
        };
        updated.default_format = match format_drop.selected() {
            1 => OutputFormat::Jpeg,
            2 => OutputFormat::Webp,
            _ => OutputFormat::Png,
        };
        updated.jpeg_quality = jpeg_quality.value() as u8;
        updated.webp_quality = webp_quality.value() as u8;
        updated.capture_delay = delay_spin.value() as u32;
        updated.show_cursor = cursor_switch.is_active();
        updated.auto_copy_clipboard = clipboard_switch.is_active();
        updated.notifications = notification_switch.is_active();
        on_save(updated);
        window_for_accept.close();
    });

    window.present();
}

/// Choose one Hyprland client window.
pub fn choose_window(
    parent: &impl IsA<Window>,
    windows: Vec<WindowInfo>,
    on_accept: impl Fn(WindowInfo) + 'static,
) {
    let (window, root) = dialog(parent, "Select a Window", 560);
    let heading = Label::builder()
        .label("Choose the window to capture")
        .xalign(0.0)
        .css_classes(["leos-h3"])
        .build();
    root.append(&heading);

    let list = ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.add_css_class("boxed-list");

    if windows.is_empty() {
        let empty = Label::builder()
            .label("No Hyprland windows were found.")
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build();
        root.append(&empty);
    } else {
        for (index, info) in windows.iter().enumerate() {
            let row = ListBoxRow::new();
            row.set_tooltip_text(Some(&format!(
                "{} x {} at {},{} on workspace {}",
                info.width, info.height, info.x, info.y, info.workspace
            )));
            let content = Box::new(Orientation::Vertical, 2);
            content.set_margin_top(8);
            content.set_margin_bottom(8);
            content.set_margin_start(10);
            content.set_margin_end(10);
            let title = Label::builder()
                .label(info.display_label())
                .xalign(0.0)
                .ellipsize(gtk4::pango::EllipsizeMode::End)
                .build();
            title.add_css_class("leos-h3");
            let detail = Label::builder()
                .label(format!(
                    "{} x {}  •  workspace {}",
                    info.width, info.height, info.workspace
                ))
                .xalign(0.0)
                .css_classes(["dim-label"])
                .build();
            content.append(&title);
            content.append(&detail);
            row.set_child(Some(&content));
            row.set_activatable(true);
            list.append(&row);
            let _ = index;
        }
    }

    let scrolled = ScrolledWindow::new();
    scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scrolled.set_min_content_height(280);
    scrolled.set_child(Some(&list));
    scrolled.set_vexpand(true);
    root.append(&scrolled);

    let cancel = cancel_button();
    let accept = accept_button("Capture");
    accept.set_sensitive(!windows.is_empty());
    root.append(&button_row(&cancel, &accept));

    let window_for_cancel = window.clone();
    cancel.connect_clicked(move |_| window_for_cancel.close());

    let windows = Rc::new(windows);
    let list_for_activate = list.clone();
    let window_for_activate = window.clone();
    let windows_for_activate = windows.clone();
    let activate: Rc<dyn Fn()> = {
        let on_accept = Rc::new(std::cell::RefCell::new(Some(on_accept)));
        let window = window_for_activate;
        let list = list_for_activate;
        let windows = windows_for_activate;
        Rc::new(move || {
            let Some(row) = list.selected_row() else {
                return;
            };
            let index = row.index();
            if let Some(info) = windows.get(index as usize).cloned() {
                if let Some(callback) = on_accept.borrow_mut().take() {
                    callback(info);
                }
                window.close();
            }
        })
    };

    let activate_for_accept = activate.clone();
    accept.connect_clicked(move |_| activate_for_accept());
    let activate_for_row = activate;
    list.connect_row_activated(move |_, _| activate_for_row());

    window.present();
}

/// Ask for confirmation before a destructive action.
pub fn confirm(
    parent: &impl IsA<Window>,
    message: &str,
    detail: &str,
    accept_label: &str,
    on_accept: impl Fn() + 'static,
) {
    let dialog = AlertDialog::builder()
        .message(message)
        .detail(detail)
        .modal(true)
        .buttons(["Cancel", accept_label])
        .cancel_button(0)
        .default_button(0)
        .build();
    let parent = parent.upcast_ref::<Window>().clone();
    dialog.choose(
        Some(&parent),
        None::<&gtk4::gio::Cancellable>,
        move |result| {
            if result == Ok(1) {
                on_accept();
            }
        },
    );
}

/// Show a non-blocking informational dialog.
pub fn info(parent: &impl IsA<Window>, message: &str, detail: &str) {
    let dialog = AlertDialog::builder()
        .message(message)
        .detail(detail)
        .modal(true)
        .buttons(["Close"])
        .cancel_button(0)
        .default_button(0)
        .build();
    let parent = parent.upcast_ref::<Window>().clone();
    dialog.choose(Some(&parent), None::<&gtk4::gio::Cancellable>, |_| {});
}

/// Show a non-blocking error dialog.
pub fn error(parent: &impl IsA<Window>, message: &str, detail: &str) {
    let dialog = AlertDialog::builder()
        .message(message)
        .detail(detail)
        .modal(true)
        .buttons(["Close"])
        .cancel_button(0)
        .default_button(0)
        .build();
    let parent = parent.upcast_ref::<Window>().clone();
    dialog.choose(Some(&parent), None::<&gtk4::gio::Cancellable>, |_| {});
}
