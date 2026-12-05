//! LEOS Wallpapers — gallery and live hyprpaper application.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Button, FlowBox, Picture, SelectionMode};
use leos_design::tokens::{SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5};
use leos_design::widgets as ui;
use mark_wallpaper_ui::WallpaperManager;

const APP_ID: &str = "com.marklinux.wallpaper";
const DEFAULT_WALLPAPER: &str = "/usr/share/marklinux/wallpapers/marklinux-glass.png";

fn wallpaper_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_owned()
}

fn preview(path: &str, width: i32, height: i32) -> Picture {
    let picture = Picture::for_filename(path);
    picture.set_content_fit(gtk4::ContentFit::Cover);
    picture.set_can_shrink(true);
    picture.set_size_request(width, height);
    picture.add_css_class("leos-wallpaper-preview");
    picture
}

fn gallery_tile(path: &str, selected: &Rc<RefCell<String>>) -> Button {
    let button = Button::builder().build();
    button.add_css_class("leos-wallpaper-tile");
    if selected.borrow().as_str() == path {
        button.add_css_class("leos-wallpaper-selected");
    }
    let content = ui::vbox(SPACE_2);
    content.append(&preview(path, 250, 140));
    let name = ui::small(&wallpaper_name(path));
    name.set_halign(gtk4::Align::Center);
    content.append(&name);
    button.set_child(Some(&content));
    button.set_tooltip_text(Some(path));
    button
}

fn main() {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        leos_design::theme::install();
    });
    app.connect_activate(build_ui);
    app.run();
}

fn build_ui(app: &Application) {
    leos_design::theme::install();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Wallpapers")
        .default_width(980)
        .default_height(760)
        .build();
    window.add_css_class(leos_design::WINDOW_CLASS);

    let manager = WallpaperManager::load();
    let current = manager.settings().wallpaper.clone();
    let selected = Rc::new(RefCell::new(current.clone()));

    let root = ui::vbox(SPACE_4);
    root.add_css_class(leos_design::ROOT_CLASS);
    root.set_margin_top(SPACE_4);
    root.set_margin_bottom(SPACE_4);
    root.set_margin_start(SPACE_5);
    root.set_margin_end(SPACE_5);

    let header = ui::hbox(SPACE_4);
    header.append(&ui::brand_header());
    let title_box = ui::vbox(SPACE_1);
    title_box.set_hexpand(true);
    title_box.append(&ui::h2("Wallpapers"));
    header.append(&title_box);
    root.append(&header);

    let current_card = ui::vbox(SPACE_3);
    let current_title = ui::h2(&wallpaper_name(&current));
    current_card.append(&current_title);
    let current_preview = preview(&current, 760, 300);
    current_card.append(&current_preview);
    let current_path = ui::muted(&current);
    current_path.set_selectable(true);
    current_card.append(&current_path);

    let actions = ui::hbox(SPACE_2);
    let apply = ui::primary_button("Set wallpaper");
    let status = ui::small("");
    status.set_hexpand(true);
    status.set_halign(gtk4::Align::End);
    actions.append(&apply);
    actions.append(&status);
    current_card.append(&actions);
    root.append(&ui::card_titled(
        "Current wallpaper",
        Some("Applied through the running hyprpaper IPC."),
        &current_card,
    ));

    let gallery_box = ui::vbox(SPACE_3);
    let gallery = FlowBox::builder()
        .selection_mode(SelectionMode::None)
        .max_children_per_line(3)
        .min_children_per_line(1)
        .row_spacing(SPACE_2 as u32)
        .column_spacing(SPACE_2 as u32)
        .homogeneous(true)
        .build();
    gallery.add_css_class("leos-wallpaper-grid");
    gallery_box.append(&gallery);

    let footer = ui::hbox(SPACE_2);
    let selected_label = ui::small("");
    selected_label.set_hexpand(true);
    footer.append(&selected_label);
    let choose = ui::button("Apply selection", "");
    footer.append(&choose);
    let reset = ui::ghost_button("Restore default");
    footer.append(&reset);
    gallery_box.append(&footer);

    let note = ui::vbox(SPACE_1);
    note.append(&ui::muted(
        "hyprpaper scales every image to fill the monitor. Fit, stretch, and tiled modes are not supported by this backend and are therefore not offered.",
    ));
    note.append(&ui::muted(
        "Video wallpapers are not supported in this image: no mpvpaper or swww backend is installed.",
    ));
    gallery_box.append(&note);

    root.append(&ui::card_titled(
        "Gallery",
        Some("Images from /usr/share/marklinux/wallpapers and the system background directories."),
        &gallery_box,
    ));
    let scroller = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&root)
        .build();
    scroller.add_css_class("leos-scroll");
    scroller.set_vexpand(true);

    let entries = Rc::new(RefCell::new(WallpaperManager::available_wallpapers()));
    let tiles: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    let set_selection: Rc<dyn Fn(&str)> = {
        let selected = selected.clone();
        let selected_label = selected_label.clone();
        let tiles = tiles.clone();
        let current_title = current_title.clone();
        let current_path = current_path.clone();
        let current_preview = current_preview.clone();
        Rc::new(move |path: &str| {
            *selected.borrow_mut() = path.to_owned();
            selected_label.set_label(&format!("Selected: {}", wallpaper_name(path)));
            current_title.set_label(&wallpaper_name(path));
            current_path.set_label(path);
            current_preview.set_filename(Some(path));
            for (tile_path, tile) in tiles.borrow().iter() {
                if tile_path == path {
                    tile.add_css_class("leos-wallpaper-selected");
                } else {
                    tile.remove_css_class("leos-wallpaper-selected");
                }
            }
        })
    };

    let populate: Rc<dyn Fn()> = {
        let gallery = gallery.clone();
        let tiles = tiles.clone();
        let selected = selected.clone();
        let selected_label = selected_label.clone();
        let entries = entries.clone();
        let set_selection = set_selection.clone();
        Rc::new(move || {
            while let Some(child) = gallery.first_child() {
                gallery.remove(&child);
            }
            tiles.borrow_mut().clear();
            for path in entries.borrow().iter() {
                let tile = gallery_tile(path, &selected);
                let clicked_path = path.clone();
                let setter = set_selection.clone();
                tile.connect_clicked(move |_| setter(&clicked_path));
                tiles.borrow_mut().push((path.clone(), tile.clone()));
                gallery.insert(&tile, -1);
            }
            selected_label.set_label(&format!("Selected: {}", wallpaper_name(&selected.borrow())));
        })
    };
    populate();

    let perform_apply: Rc<dyn Fn()> = {
        let selected = selected.clone();
        let status = status.clone();
        Rc::new(move || {
            let path = selected.borrow().clone();
            let mut manager = WallpaperManager::load();
            manager.set_wallpaper(&path);
            let mut result = manager.apply_now();
            if result.is_err() {
                // hyprpaper may not be running; start it and retry once.
                let _ = WallpaperManager::start_hyprpaper();
                std::thread::sleep(std::time::Duration::from_millis(500));
                result = manager.apply_now();
            }
            let conf = manager.write_user_conf();
            let message = match (&result, &conf) {
                (Ok(()), Ok(path)) => format!(
                    "Applied {} · configuration written to {}",
                    wallpaper_name(&selected.borrow()),
                    path.display()
                ),
                (Ok(()), Err(error)) => {
                    format!("Applied, but configuration was not written: {error}")
                }
                (Err(error), Ok(_)) => format!("Could not apply wallpaper: {error}"),
                (Err(error), Err(_)) => format!("Could not apply wallpaper: {error}"),
            };
            status.set_label(&message);
        })
    };

    apply.connect_clicked({
        let perform_apply = perform_apply.clone();
        move |_| perform_apply()
    });
    choose.connect_clicked({
        let perform_apply = perform_apply.clone();
        move |_| perform_apply()
    });
    reset.connect_clicked({
        let set_selection = set_selection.clone();
        let status = status.clone();
        move |_| {
            if Path::new(DEFAULT_WALLPAPER).is_file() {
                set_selection(DEFAULT_WALLPAPER);
                status.set_label("Default wallpaper selected. Choose Set wallpaper to apply.");
            } else {
                status.set_label("The default wallpaper is missing from this image.");
            }
        }
    });

    let refresh = ui::icon_button("view-refresh-symbolic", "Rescan wallpaper directories");
    refresh.connect_clicked({
        let entries = entries.clone();
        let populate = populate.clone();
        let status = status.clone();
        move |_| {
            *entries.borrow_mut() = WallpaperManager::available_wallpapers();
            populate();
            status.set_label("Wallpaper directories rescanned.");
        }
    });
    header.append(&refresh);

    window.set_child(Some(&scroller));
    window.present();
}
