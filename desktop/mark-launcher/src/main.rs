//! LEOS Launcher — searchable application grid for Mark Linux.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Entry, EventControllerKey, FlowBox,
    Image, Label, ScrolledWindow, SelectionMode,
};
use leos_design::tokens::{SPACE_2, SPACE_3, SPACE_4, SPACE_5};
use leos_design::widgets as ui;
use mark_launcher::{
    DesktopEntry, LauncherBackend, category_label, load_recent, push_recent, recent_path,
    save_recent,
};

const APP_ID: &str = "com.marklinux.launcher";
const RECENT_LIMIT: usize = 8;

fn main() {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        leos_design::theme::install();
    });
    app.connect_activate(build_ui);
    app.run();
}

fn icon_widget(entry: &DesktopEntry) -> Image {
    let theme = gtk4::gdk::Display::default().map(|display| gtk4::IconTheme::for_display(&display));
    if let Some(icon) = &entry.icon {
        if icon.starts_with('/') && Path::new(icon).is_file() {
            let image = Image::from_file(icon);
            image.set_pixel_size(42);
            return image;
        }
        if theme
            .as_ref()
            .map(|theme| theme.has_icon(icon))
            .unwrap_or(false)
        {
            let image = Image::from_icon_name(icon);
            image.set_pixel_size(42);
            return image;
        }
    }
    let image = Image::from_icon_name("application-x-executable-symbolic");
    image.set_pixel_size(42);
    image
}

fn launch(entry: &DesktopEntry) -> Result<(), String> {
    // Find the AppInfo matching the desktop file path
    let apps = gio::AppInfo::all();
    let entry_path_str = entry.path.to_str().unwrap_or("");
    let info = apps
        .iter()
        .find(|app| {
            // Check if this app's desktop file matches our entry path
            if let Some(app_path) = app.commandline() {
                app_path.to_string_lossy().contains(entry_path_str)
            } else {
                false
            }
        })
        .ok_or_else(|| format!("No AppInfo found for {}", entry.path.display()))?;

    let context = gtk4::gdk::Display::default().map(|display| display.app_launch_context());
    info.launch(&[], context.as_ref())
        .map_err(|error| error.to_string())
}

fn tile(entry: &DesktopEntry, window: &ApplicationWindow, status: &Label) -> Button {
    let button = Button::builder().build();
    button.add_css_class("leos-app-tile");
    button.set_tooltip_text(Some(&match &entry.description {
        Some(description) => format!("{}\n{}", entry.name, description),
        None => entry.name.clone(),
    }));

    let content = ui::vbox(SPACE_2);
    content.set_halign(gtk4::Align::Center);
    content.set_valign(gtk4::Align::Center);
    content.set_margin_top(SPACE_3);
    content.set_margin_bottom(SPACE_3);
    content.set_margin_start(SPACE_2);
    content.set_margin_end(SPACE_2);
    let image = icon_widget(entry);
    image.set_halign(gtk4::Align::Center);
    content.append(&image);
    let name = ui::label(&entry.name);
    name.set_halign(gtk4::Align::Center);
    name.set_justify(gtk4::Justification::Center);
    name.set_wrap(true);
    name.set_max_width_chars(16);
    name.set_lines(2);
    name.add_css_class("leos-app-name");
    content.append(&name);
    button.set_child(Some(&content));

    let entry = entry.clone();
    let window = window.clone();
    let status = status.clone();
    button.connect_clicked(move |_| match launch(&entry) {
        Ok(()) => {
            let path = recent_path();
            let mut recent = load_recent(&path);
            push_recent(&mut recent, &entry.id, RECENT_LIMIT);
            let _ = save_recent(&path, &recent);
            window.close();
        }
        Err(error) => status.set_label(&format!("Could not launch {}: {error}", entry.name)),
    });
    button
}

fn rebuild(
    flow: &FlowBox,
    recent_box: &GtkBox,
    recent_section: &GtkBox,
    grid_title: &Label,
    count: &Label,
    search: &Entry,
    category: &str,
    entries: &[DesktopEntry],
    recent: &[String],
    window: &ApplicationWindow,
    status: &Label,
) {
    while let Some(child) = flow.first_child() {
        flow.remove(&child);
    }
    while let Some(child) = recent_box.first_child() {
        recent_box.remove(&child);
    }

    let query = search.text().to_string();
    let lowered = query.trim().to_lowercase();
    let mut visible: Vec<&DesktopEntry> = entries
        .iter()
        .filter(|entry| category == "All" || category_label(entry) == category)
        .filter(|entry| {
            if lowered.is_empty() {
                return true;
            }
            entry.name.to_lowercase().contains(&lowered)
                || entry
                    .description
                    .as_deref()
                    .map(|description| description.to_lowercase().contains(&lowered))
                    .unwrap_or(false)
                || entry.id.to_lowercase().contains(&lowered)
                || entry
                    .categories
                    .iter()
                    .any(|value| value.to_lowercase().contains(&lowered))
        })
        .collect();
    visible.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    let show_recent = lowered.is_empty() && category == "All" && !recent.is_empty();
    recent_section.set_visible(show_recent);
    if show_recent {
        for id in recent.iter().take(6) {
            if let Some(entry) = entries.iter().find(|entry| &entry.id == id) {
                recent_box.append(&tile(entry, window, status));
            }
        }
    }

    grid_title.set_label(if category == "All" {
        "All applications"
    } else {
        category
    });

    for entry in &visible {
        flow.insert(&tile(entry, window, status), -1);
    }

    count.set_label(&format!(
        "{} application{}",
        visible.len(),
        if visible.len() == 1 { "" } else { "s" }
    ));

    if visible.is_empty() {
        let empty = ui::empty_state(
            "system-search-symbolic",
            "No applications found",
            "Try a different search term or category.",
        );
        flow.insert(&empty, -1);
    }
}

fn build_ui(app: &Application) {
    leos_design::theme::install();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Applications")
        .default_width(920)
        .default_height(740)
        .build();
    window.add_css_class(leos_design::WINDOW_CLASS);

    let root = ui::vbox(SPACE_4);
    root.add_css_class(leos_design::ROOT_CLASS);
    root.set_margin_top(SPACE_4);
    root.set_margin_bottom(SPACE_4);
    root.set_margin_start(SPACE_5);
    root.set_margin_end(SPACE_5);

    let header = ui::hbox(SPACE_4);
    header.append(&ui::brand_header());
    let search = Entry::builder()
        .placeholder_text("Search applications…")
        .hexpand(true)
        .build();
    search.add_css_class("leos-search");
    header.append(&search);
    let close = ui::icon_button("window-close-symbolic", "Close (Esc)");
    let close_window = window.clone();
    close.connect_clicked(move |_| close_window.close());
    header.append(&close);
    root.append(&header);

    let backend = LauncherBackend::scan();
    let entries = backend.entries().to_vec();
    let recent = Rc::new(RefCell::new(load_recent(&recent_path())));

    let chips_scroller = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .build();
    let chips = ui::hbox(SPACE_2);
    chips_scroller.set_child(Some(&chips));
    root.append(&chips_scroller);

    let mut categories: Vec<String> = entries
        .iter()
        .map(category_label)
        .filter(|label| *label != "Other")
        .map(str::to_owned)
        .collect();
    categories.sort();
    categories.dedup();
    categories.insert(0, "All".to_owned());

    let flow = FlowBox::builder()
        .selection_mode(SelectionMode::None)
        .max_children_per_line(6)
        .min_children_per_line(2)
        .row_spacing(SPACE_2 as u32)
        .column_spacing(SPACE_2 as u32)
        .homogeneous(true)
        .build();
    flow.add_css_class("leos-app-grid");
    flow.set_valign(gtk4::Align::Start);

    let recent_section = ui::vbox(SPACE_2);
    recent_section.append(&ui::section_label("Recent"));
    let recent_box = ui::hbox(SPACE_2);
    recent_box.set_homogeneous(false);
    recent_section.append(&recent_box);
    root.append(&recent_section);

    let grid_title = ui::section_label("All applications");
    root.append(&grid_title);

    let count = ui::small("");
    let grid_area = ui::vbox(SPACE_2);
    grid_area.append(&flow);
    let scroll = ui::page_scroll(&grid_area);
    root.append(&scroll);

    let footer = ui::hbox(SPACE_3);
    footer.append(&count);
    let status = ui::small("");
    status.set_hexpand(true);
    status.set_halign(gtk4::Align::End);
    footer.append(&status);
    root.append(&footer);

    let category = Rc::new(RefCell::new("All".to_owned()));
    let rebuild_now: Rc<dyn Fn()> = {
        let flow = flow.clone();
        let recent_box = recent_box.clone();
        let recent_section = recent_section.clone();
        let grid_title = grid_title.clone();
        let count = count.clone();
        let search = search.clone();
        let category = category.clone();
        let recent = recent.clone();
        let entries = entries.clone();
        let window = window.clone();
        let status = status.clone();
        Rc::new(move || {
            rebuild(
                &flow,
                &recent_box,
                &recent_section,
                &grid_title,
                &count,
                &search,
                &category.borrow(),
                &entries,
                &recent.borrow(),
                &window,
                &status,
            );
        })
    };

    let chip_buttons: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    for label in &categories {
        let button = ui::button(label, "");
        button.add_css_class("leos-chip");
        if label == "All" {
            button.add_css_class("leos-chip-active");
        }
        let name = label.clone();
        let category = category.clone();
        let chip_state = chip_buttons.clone();
        let rebuild_now = rebuild_now.clone();
        button.connect_clicked(move |_| {
            *category.borrow_mut() = name.clone();
            for (chip, widget) in chip_state.borrow().iter() {
                if chip == &name {
                    widget.add_css_class("leos-chip-active");
                } else {
                    widget.remove_css_class("leos-chip-active");
                }
            }
            rebuild_now();
        });
        chip_buttons
            .borrow_mut()
            .push((label.clone(), button.clone()));
        chips.append(&button);
    }

    search.connect_changed({
        let rebuild_now = rebuild_now.clone();
        move |_| rebuild_now()
    });

    let launch_first: Rc<dyn Fn()> = {
        let entries = entries.clone();
        let search = search.clone();
        let category = category.clone();
        let window = window.clone();
        let status = status.clone();
        Rc::new(move || {
            let query = search.text().to_string();
            let lowered = query.trim().to_lowercase();
            let entry = entries
                .iter()
                .filter(|entry| {
                    category.borrow().as_str() == "All" || {
                        category_label(entry) == category.borrow().as_str()
                    }
                })
                .find(|entry| {
                    lowered.is_empty()
                        || entry.name.to_lowercase().contains(&lowered)
                        || entry.id.to_lowercase().contains(&lowered)
                });
            let Some(entry) = entry else {
                status.set_label("No matching application.");
                return;
            };
            match launch(entry) {
                Ok(()) => {
                    let path = recent_path();
                    let mut recent = load_recent(&path);
                    push_recent(&mut recent, &entry.id, RECENT_LIMIT);
                    let _ = save_recent(&path, &recent);
                    window.close();
                }
                Err(error) => {
                    status.set_label(&format!("Could not launch {}: {error}", entry.name))
                }
            }
        })
    };
    search.connect_activate({
        let launch_first = launch_first.clone();
        move |_| launch_first()
    });

    let keys = EventControllerKey::new();
    let key_window = window.clone();
    let key_search = search.clone();
    keys.connect_key_pressed(move |_, keyval, _keycode, state| {
        use gtk4::gdk::Key;
        if keyval == Key::Escape {
            key_window.close();
            return glib::Propagation::Stop;
        }
        if (keyval == Key::f || keyval == Key::F)
            && state.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
        {
            key_search.grab_focus();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);

    window.set_child(Some(&root));
    rebuild_now();
    window.present();
    search.grab_focus();
}
