//! LEOS Mark Linux Installer.
//!
//! A five-step wizard over the real installation engine. Destructive work is
//! only started after the user types ERASE on the review page; the GUI writes
//! a one-time token, starts the engine through the existing polkit wrapper,
//! and streams its real progress back into this window.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Entry, Image, Picture, ProgressBar,
    ScrolledWindow, Spinner, Stack, TextBuffer, TextView,
};
use leos_design::tokens::{SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5};
use leos_design::widgets as ui;
use mark_installer::backend::{
    InstallEvent, InstallerBackend, confirmation_path, write_confirmation_token,
};
use mark_installer::config::{
    DiskInfo, FILESYSTEMS, InstallRequest, KEYBOARD_LAYOUTS, MINIMUM_DISK_BYTES,
    PERFORMANCE_PROFILES, cpu_summary, erase_confirmed, live_medium_disk, memory_summary,
    parse_lsblk_disks, recommended_profile, time_zones, username_allowed, valid_hostname,
};

const APP_ID: &str = "com.marklinux.installer";

const STEPS: &[(&str, &str, &str)] = &[
    ("welcome", "Welcome", "go-home-symbolic"),
    ("disk", "Disk", "drive-harddisk-symbolic"),
    ("account", "Account", "avatar-default-symbolic"),
    ("system", "System", "preferences-system-symbolic"),
    ("review", "Review", "document-print-preview-symbolic"),
    ("install", "Install", "system-run-symbolic"),
];

const KEYBOARD_LABELS: &[&str] = &[
    "English (US)",
    "English (UK)",
    "German",
    "French",
    "Spanish",
    "Italian",
    "Portuguese",
    "Brazilian Portuguese",
    "Russian",
    "Chinese",
    "Japanese",
    "Korean",
    "Australian English",
    "Canadian English/French",
];

fn clear(container: &GtkBox) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

fn page(title: &str, description: &str, body: &GtkBox) -> ScrolledWindow {
    let content = ui::vbox(SPACE_5);
    content.set_margin_top(SPACE_5);
    content.set_margin_bottom(SPACE_5);
    content.set_margin_start(SPACE_5 + SPACE_2);
    content.set_margin_end(SPACE_5 + SPACE_2);
    content.append(&ui::page_header(title, description));
    content.append(body);
    ui::page_scroll(&content)
}

fn account_problem(
    full_name: &str,
    username: &str,
    hostname: &str,
    password: &str,
    confirmation: &str,
) -> Option<String> {
    if full_name.trim().is_empty() {
        return Some("Enter the name that will be shown for this account.".to_owned());
    }
    if !username_allowed(username) {
        return Some(
            "Use a lowercase account name starting with a letter or underscore.".to_owned(),
        );
    }
    if !valid_hostname(hostname) {
        return Some("Use a lowercase hostname of letters, digits, and dashes.".to_owned());
    }
    if password.is_empty() {
        return Some("Choose a password for this account.".to_owned());
    }
    if password != confirmation {
        return Some("The two passwords do not match.".to_owned());
    }
    None
}

fn disk_row(disk: &DiskInfo) -> Button {
    let button = Button::new();
    button.add_css_class("leos-disk-row");
    let badge = ui::badge("WHOLE DISK", "");
    let subtitle = format!("{} · {}", disk.human_size(), disk.model);
    let row = ui::setting_row(&disk.path, Some(&subtitle), &badge);
    row.set_margin_top(SPACE_2);
    row.set_margin_bottom(SPACE_2);
    button.set_child(Some(&row));
    button
}

fn welcome_page() -> ScrolledWindow {
    let body = ui::vbox(SPACE_4);

    let hero = ui::hbox(SPACE_5);
    hero.set_valign(gtk4::Align::Center);
    let logo_box = ui::vbox(0);
    logo_box.set_valign(gtk4::Align::Center);
    if Path::new(ui::LOGO_PATH).is_file() {
        let picture = Picture::for_filename(ui::LOGO_PATH);
        picture.set_content_fit(gtk4::ContentFit::Contain);
        picture.set_size_request(112, 112);
        logo_box.append(&picture);
    } else {
        let image = Image::from_icon_name("application-x-executable-symbolic");
        image.set_pixel_size(96);
        logo_box.append(&image);
    }
    hero.append(&logo_box);

    let hero_text = ui::vbox(SPACE_2);
    hero_text.set_hexpand(true);
    let title = ui::h1("Install Mark Linux");
    hero_text.append(&title);
    let subtitle = ui::subtitle(
        "A real installation: GPT partitioning, your account, and a copy of the running live system onto the disk you choose.",
    );
    hero_text.append(&subtitle);
    hero.append(&hero_text);
    body.append(&hero);

    let facts = ui::vbox(SPACE_2);
    facts.append(&ui::value_row("Processor", &cpu_summary()));
    facts.append(&ui::value_row("Memory", &memory_summary()));
    facts.append(&ui::value_row(
        "Recommended profile",
        &recommended_profile(),
    ));
    facts.append(&ui::value_row(
        "Firmware",
        if Path::new("/sys/firmware/efi").exists() {
            "UEFI"
        } else {
            "Legacy BIOS"
        },
    ));
    body.append(&ui::card_titled(
        "This machine",
        Some("Read-only hardware inventory from procfs and sysfs."),
        &facts,
    ));

    let copy = ui::vbox(SPACE_2);
    copy.append(&ui::muted(
        "The installer writes a GPT layout with a FAT32 boot partition, an optional swap partition, and an ext4 or btrfs root. GRUB is installed for UEFI and legacy BIOS.",
    ));
    copy.append(&ui::muted(
        "Every file from this live image is copied to the target disk. The live medium itself is excluded from the disk list.",
    ));
    body.append(&ui::card_titled("What will happen", None, &copy));

    let limits = ui::vbox(SPACE_2);
    for (feature, note) in [
        ("LVM", "Not implemented in this release."),
        ("Disk encryption", "Not implemented in this release."),
        ("Custom partitioning", "Not implemented in this release."),
        ("Recovery partition", "Not implemented in this release."),
        (
            "MAI Android integration",
            "Not implemented in this release.",
        ),
    ] {
        limits.append(&ui::setting_row(
            feature,
            Some(note),
            &ui::badge("UNAVAILABLE", "warn"),
        ));
    }
    body.append(&ui::card_titled(
        "Not offered here",
        Some("These capabilities are not present in this image, so the installer does not pretend to provide them."),
        &limits,
    ));

    body.append(&ui::muted(
        "No disk is touched until you type ERASE on the review page.",
    ));
    page(
        "Welcome",
        "Set up this computer with the LEOS desktop.",
        &body,
    )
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
        .title("Install Mark Linux")
        .default_width(1100)
        .default_height(780)
        .build();
    window.add_css_class(leos_design::WINDOW_CLASS);

    let installing = Rc::new(Cell::new(false));
    let current = Rc::new(Cell::new(0usize));

    let root = ui::hbox(0);
    root.add_css_class(leos_design::ROOT_CLASS);

    let sidebar = ui::vbox(SPACE_2);
    sidebar.add_css_class("leos-sidebar");
    sidebar.set_size_request(250, -1);
    let brand = ui::brand_header();
    brand.set_margin_top(SPACE_4);
    brand.set_margin_bottom(SPACE_4);
    brand.set_margin_start(SPACE_3);
    brand.set_margin_end(SPACE_3);
    sidebar.append(&brand);
    sidebar.append(&ui::section_label("Installation"));
    root.append(&sidebar);

    let right = ui::vbox(0);
    right.set_hexpand(true);
    right.set_vexpand(true);

    let stack = Stack::new();
    stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    stack.set_transition_duration(160);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    // --- shared fields -----------------------------------------------------
    let disks: Rc<RefCell<Vec<DiskInfo>>> = Rc::new(RefCell::new(Vec::new()));
    let selected: Rc<RefCell<Option<DiskInfo>>> = Rc::new(RefCell::new(None));

    let (full_name_box, full_name) = ui::labelled_entry("Full name", "Mark");
    full_name.set_text("Mark");
    let (username_box, username) = ui::labelled_entry("Account name", "mark");
    username.set_text("mark");
    let (hostname_box, hostname) = ui::labelled_entry("Hostname", "marklinux");
    hostname.set_text("marklinux");
    let (password_box, password) = ui::labelled_entry("Password", "Choose a password");
    password.set_visibility(false);
    password.set_input_purpose(gtk4::InputPurpose::Password);
    let (confirm_box, confirm) = ui::labelled_entry("Confirm password", "Repeat the password");
    confirm.set_visibility(false);
    confirm.set_input_purpose(gtk4::InputPurpose::Password);
    let account_status = ui::small("");

    let zones = Rc::new(time_zones());
    let zone_labels: Vec<&str> = zones.iter().map(String::as_str).collect();
    let (timezone_box, timezone) = ui::labelled_dropdown("Time zone", &zone_labels);
    timezone.set_enable_search(true);
    if let Some(index) = zones.iter().position(|zone| zone == "UTC") {
        timezone.set_selected(index as u32);
    }
    let (keyboard_box, keyboard) = ui::labelled_dropdown("Keyboard layout", KEYBOARD_LABELS);
    keyboard.set_enable_search(true);
    let profile_choices: Vec<&str> = PERFORMANCE_PROFILES.to_vec();
    let (profile_box, profile) = ui::labelled_dropdown("Performance profile", &profile_choices);
    if let Some(index) = PERFORMANCE_PROFILES
        .iter()
        .position(|value| *value == recommended_profile())
    {
        profile.set_selected(index as u32);
    }
    let filesystem_choices = [
        "ext4 — mature and widely supported",
        "btrfs — snapshot-ready copy-on-write",
    ];
    let (filesystem_box, filesystem) =
        ui::labelled_dropdown("Root filesystem", &filesystem_choices);
    let (swap_row, swap) = ui::switch_row(
        "Create a swap partition",
        Some("A swap partition is sized from the target disk."),
        true,
    );
    let system_status = ui::small("");

    let typed_erase = Entry::builder().placeholder_text("Type ERASE").build();
    typed_erase.add_css_class("leos-entry");
    let review_status = ui::small("");
    let review_summary = ui::vbox(SPACE_1);
    let install_button = ui::primary_button("Install Mark Linux");
    install_button.set_sensitive(false);

    // --- pages -------------------------------------------------------------
    let welcome = welcome_page();
    stack.add_titled(&welcome, Some(STEPS[0].0), STEPS[0].1);

    let disk_list = ui::vbox(SPACE_2);
    let selected_label = ui::small("No disk selected.");
    let live_note = ui::muted("");
    let disk_status = ui::small("");
    let rows: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    let select_disk: Rc<dyn Fn(&str)> = {
        let disks = disks.clone();
        let selected = selected.clone();
        let rows = rows.clone();
        let selected_label = selected_label.clone();
        Rc::new(move |path: &str| {
            let found = disks
                .borrow()
                .iter()
                .find(|disk| disk.path == path)
                .cloned();
            *selected.borrow_mut() = found.clone();
            for (row_path, button) in rows.borrow().iter() {
                if row_path == path {
                    button.add_css_class("leos-disk-selected");
                } else {
                    button.remove_css_class("leos-disk-selected");
                }
            }
            selected_label.set_label(&match found {
                Some(disk) => format!(
                    "Selected: {} · {} · {}",
                    disk.path,
                    disk.human_size(),
                    disk.model
                ),
                None => "No disk selected.".to_owned(),
            });
        })
    };

    let refresh_disks: Rc<dyn Fn()> = {
        let disks = disks.clone();
        let selected = selected.clone();
        let rows = rows.clone();
        let disk_list = disk_list.clone();
        let selected_label = selected_label.clone();
        let live_note = live_note.clone();
        let disk_status = disk_status.clone();
        let select_disk = select_disk.clone();
        Rc::new(move || {
            clear(&disk_list);
            rows.borrow_mut().clear();
            disk_status.set_label("");
            let output = Command::new("lsblk")
                .args([
                    "--json",
                    "--bytes",
                    "--nodeps",
                    "--output",
                    "PATH,SIZE,MODEL,TYPE,RO",
                ])
                .output();
            let mut found = match output {
                Ok(output) if output.status.success() => {
                    parse_lsblk_disks(&String::from_utf8_lossy(&output.stdout))
                }
                Ok(output) => {
                    disk_status.set_label(&format!(
                        "lsblk failed: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    ));
                    Vec::new()
                }
                Err(error) => {
                    disk_status.set_label(&format!("Could not run lsblk: {error}"));
                    Vec::new()
                }
            };
            let live = live_medium_disk();
            if let Some(live) = &live {
                found.retain(|disk| &disk.path != live);
                live_note.set_label(&format!(
                    "The live installation medium ({live}) is excluded and cannot be erased."
                ));
            } else {
                live_note.set_label("");
            }
            *disks.borrow_mut() = found.clone();
            let previous = selected.borrow().as_ref().map(|disk| disk.path.clone());
            *selected.borrow_mut() = None;
            if found.is_empty() {
                disk_list.append(&ui::empty_state(
                    "drive-harddisk-symbolic",
                    "No eligible disk",
                    "Mark Linux needs a writable whole disk of at least 20 GiB. Nothing was changed.",
                ));
            } else {
                for disk in &found {
                    let button = disk_row(disk);
                    let choose = select_disk.clone();
                    let path = disk.path.clone();
                    button.connect_clicked(move |_| choose(&path));
                    rows.borrow_mut().push((disk.path.clone(), button.clone()));
                    disk_list.append(&button);
                }
            }
            if let Some(previous) = previous {
                if found.iter().any(|disk| disk.path == previous) {
                    select_disk(&previous);
                }
            }
            if selected.borrow().is_none() {
                selected_label.set_label(&format!(
                    "{} eligible disk{} found. Choose one.",
                    found.len(),
                    if found.len() == 1 { "" } else { "s" }
                ));
            }
        })
    };

    let disk_body = ui::vbox(SPACE_4);
    let disk_header = ui::hbox(SPACE_3);
    let disk_header_text = ui::vbox(SPACE_1);
    disk_header_text.set_hexpand(true);
    disk_header_text.append(&ui::h3("Writable whole disks"));
    disk_header_text.append(&ui::muted(
        "Only whole disks of at least 20 GiB are listed. Partitions are never offered.",
    ));
    disk_header.append(&disk_header_text);
    let refresh = ui::ghost_button("Scan again");
    refresh.connect_clicked({
        let refresh_disks = refresh_disks.clone();
        move |_| refresh_disks()
    });
    disk_header.append(&refresh);
    disk_body.append(&disk_header);
    disk_body.append(&ui::card(&disk_list));
    disk_body.append(&live_note);
    disk_body.append(&selected_label);
    disk_body.append(&disk_status);
    disk_body.append(&ui::muted(
        "The next page asks for the account and the system settings. Nothing is written until the review page.",
    ));
    stack.add_titled(
        &page(
            "Choose the target disk",
            "This is the only destructive choice in the installer.",
            &disk_body,
        ),
        Some(STEPS[1].0),
        STEPS[1].1,
    );

    let account_body = ui::vbox(SPACE_4);
    let account_card = ui::vbox(SPACE_3);
    account_card.append(&full_name_box);
    account_card.append(&username_box);
    account_card.append(&hostname_box);
    account_body.append(&ui::card_titled(
        "Your account",
        Some("The account is created with the password below. The password is sent to the engine over stdin, never as a command-line argument."),
        &account_card,
    ));
    let password_card = ui::vbox(SPACE_3);
    password_card.append(&password_box);
    password_card.append(&confirm_box);
    account_body.append(&ui::card_titled("Password", None, &password_card));
    account_body.append(&account_status);
    stack.add_titled(
        &page(
            "Account",
            "This account is the administrator of the installed system.",
            &account_body,
        ),
        Some(STEPS[2].0),
        STEPS[2].1,
    );

    let system_body = ui::vbox(SPACE_4);
    let locale_card = ui::vbox(SPACE_3);
    locale_card.append(&timezone_box);
    locale_card.append(&keyboard_box);
    system_body.append(&ui::card_titled(
        "Language and time",
        Some("Time zones come from this live system's zoneinfo database."),
        &locale_card,
    ));
    let install_card = ui::vbox(SPACE_3);
    install_card.append(&filesystem_box);
    install_card.append(&swap_row);
    install_card.append(&profile_box);
    system_body.append(&ui::card_titled(
        "Storage and performance",
        Some("The engine creates the partition layout itself. LVM, encryption, custom layouts, and a separate recovery partition are not implemented."),
        &install_card,
    ));
    let unsupported = ui::vbox(SPACE_2);
    for feature in [
        "LVM",
        "Disk encryption",
        "Custom partition layout",
        "Recovery partition",
    ] {
        unsupported.append(&ui::setting_row(
            feature,
            Some("Not implemented in this release."),
            &ui::badge("UNAVAILABLE", "warn"),
        ));
    }
    system_body.append(&ui::card_titled("Unavailable options", None, &unsupported));
    system_body.append(&system_status);
    stack.add_titled(
        &page(
            "System settings",
            "These values are passed to the real installation engine.",
            &system_body,
        ),
        Some(STEPS[3].0),
        STEPS[3].1,
    );

    let review_body = ui::vbox(SPACE_4);
    let warning = ui::vbox(SPACE_2);
    warning.append(&ui::h3("This will erase the selected disk"));
    warning.append(&ui::muted(
        "Every partition and file on the target disk will be destroyed. The live installation medium is not touched.",
    ));
    review_body.append(&ui::card_titled("Before you continue", None, &warning));
    review_body.append(&ui::card_titled("Summary", None, &review_summary));
    let confirm_box = ui::vbox(SPACE_2);
    confirm_box.append(&ui::label("Type ERASE to enable the Install button"));
    confirm_box.append(&typed_erase);
    review_body.append(&ui::card_titled("Confirm erase", None, &confirm_box));
    review_body.append(&review_status);
    review_body.append(&install_button);
    stack.add_titled(
        &page(
            "Review",
            "Check every value. Installation is irreversible.",
            &review_body,
        ),
        Some(STEPS[4].0),
        STEPS[4].1,
    );

    let progress_title = ui::h1("Installing Mark Linux");
    let progress_detail = ui::small("Waiting for the installation engine…");
    let spinner = Spinner::new();
    spinner.set_size_request(24, 24);
    spinner.start();
    let progress_bar = ProgressBar::new();
    progress_bar.set_show_text(true);
    progress_bar.set_text(Some("0%"));
    let log_buffer = TextBuffer::new(None::<&gtk4::TextTagTable>);
    let log_view = TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    log_view.set_buffer(Some(&log_buffer));
    log_view.add_css_class("leos-log");
    let log_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .min_content_height(240)
        .child(&log_view)
        .build();
    let done_box = ui::hbox(SPACE_2);
    done_box.set_visible(false);
    let done_close = ui::ghost_button("Close installer");
    let done_restart = ui::primary_button("Restart now");
    done_box.append(&done_close);
    done_box.append(&done_restart);

    let progress_body = ui::vbox(SPACE_4);
    let progress_head = ui::hbox(SPACE_3);
    progress_head.append(&spinner);
    let progress_text = ui::vbox(SPACE_1);
    progress_text.set_hexpand(true);
    progress_text.append(&progress_title);
    progress_text.append(&progress_detail);
    progress_head.append(&progress_text);
    progress_body.append(&ui::card(&progress_head));
    progress_body.append(&progress_bar);
    progress_body.append(&ui::card_titled(
        "Installation log",
        Some("Output from the real engine. Do not power off while the installation is running."),
        &log_scroll,
    ));
    progress_body.append(&done_box);
    stack.add_titled(
        &page(
            "Installation",
            "Writing Mark Linux to the target disk.",
            &progress_body,
        ),
        Some(STEPS[5].0),
        STEPS[5].1,
    );

    // --- request construction ---------------------------------------------
    let build_request: Rc<dyn Fn() -> Result<InstallRequest, String>> = {
        let selected = selected.clone();
        let full_name = full_name.clone();
        let username = username.clone();
        let hostname = hostname.clone();
        let password = password.clone();
        let confirm = confirm.clone();
        let timezone = timezone.clone();
        let keyboard = keyboard.clone();
        let profile = profile.clone();
        let filesystem = filesystem.clone();
        let swap = swap.clone();
        let zones = zones.clone();
        Rc::new(move || {
            let disk = selected
                .borrow()
                .clone()
                .ok_or_else(|| "Choose a target disk on the Disk page.".to_owned())?;
            if let Some(problem) = account_problem(
                &full_name.text(),
                &username.text(),
                &hostname.text(),
                &password.text(),
                &confirm.text(),
            ) {
                return Err(problem);
            }
            let zone = zones
                .get(timezone.selected() as usize)
                .cloned()
                .ok_or_else(|| "Choose a time zone.".to_owned())?;
            let keyboard_layout = KEYBOARD_LAYOUTS
                .get(keyboard.selected() as usize)
                .copied()
                .unwrap_or("us");
            let performance_profile = PERFORMANCE_PROFILES
                .get(profile.selected() as usize)
                .copied()
                .unwrap_or("Balanced");
            let filesystem = FILESYSTEMS
                .get(filesystem.selected() as usize)
                .copied()
                .unwrap_or("ext4");
            let request = InstallRequest {
                disk_path: disk.path.clone(),
                disk_size_bytes: disk.size,
                username: username.text().to_string(),
                full_name: full_name.text().to_string(),
                password: password.text().to_string(),
                timezone: zone.clone(),
                keyboard_layout: keyboard_layout.to_owned(),
                performance_profile: performance_profile.to_owned(),
                filesystem: filesystem.to_owned(),
                include_swap: swap.is_active(),
                hostname: hostname.text().to_string(),
            };
            request.validate()?;
            if !Path::new("/usr/share/zoneinfo").join(&zone).is_file() {
                return Err(format!(
                    "The time zone {zone} is not available in this live environment."
                ));
            }
            if disk.size < MINIMUM_DISK_BYTES {
                return Err("The selected disk is too small.".to_owned());
            }
            Ok(request)
        })
    };

    let refresh_review: Rc<dyn Fn()> = {
        let build_request = build_request.clone();
        let review_summary = review_summary.clone();
        let review_status = review_status.clone();
        let install_button = install_button.clone();
        let typed_erase = typed_erase.clone();
        let installing = installing.clone();
        let selected = selected.clone();
        Rc::new(move || {
            clear(&review_summary);
            let request = build_request();
            match &request {
                Ok(request) => {
                    let disk = selected.borrow();
                    let disk_label = disk
                        .as_ref()
                        .map(|disk| {
                            format!("{} · {} · {}", disk.path, disk.human_size(), disk.model)
                        })
                        .unwrap_or_else(|| request.disk_path.clone());
                    review_summary.append(&ui::value_row("Disk", &disk_label));
                    review_summary.append(&ui::value_row(
                        "Account",
                        &format!("{} ({})", request.full_name, request.username),
                    ));
                    review_summary.append(&ui::value_row("Hostname", &request.hostname));
                    review_summary.append(&ui::value_row("Time zone", &request.timezone));
                    review_summary.append(&ui::value_row("Keyboard", &request.keyboard_layout));
                    review_summary
                        .append(&ui::value_row("Performance", &request.performance_profile));
                    review_summary.append(&ui::value_row("Filesystem", &request.filesystem));
                    review_summary.append(&ui::value_row(
                        "Swap",
                        if request.include_swap {
                            "Create a swap partition"
                        } else {
                            "No swap partition"
                        },
                    ));
                    review_summary.append(&ui::value_row("Boot", "GRUB · UEFI and legacy BIOS"));
                    review_status
                        .set_label("Everything is ready. Type ERASE below to enable installation.");
                }
                Err(error) => {
                    review_summary.append(&ui::muted(error));
                    review_status.set_label(error);
                }
            }
            install_button.set_sensitive(
                request.is_ok() && erase_confirmed(&typed_erase.text()) && !installing.get(),
            );
        })
    };

    // --- navigation --------------------------------------------------------
    let nav_buttons: Rc<RefCell<Vec<Button>>> = Rc::new(RefCell::new(Vec::new()));
    for (index, (_, title, icon_name)) in STEPS.iter().take(5).enumerate() {
        let button = Button::new();
        button.add_css_class("leos-nav-item");
        let row = ui::hbox(SPACE_3);
        row.set_margin_top(2);
        row.set_margin_bottom(2);
        row.append(&ui::icon(icon_name, 18));
        let label = ui::label(title);
        label.set_hexpand(true);
        row.append(&label);
        let number = ui::small(&format!("{}", index + 1));
        number.add_css_class("leos-step-number");
        row.append(&number);
        button.set_child(Some(&row));
        nav_buttons.borrow_mut().push(button.clone());
        sidebar.append(&button);
    }

    let footer = ui::hbox(SPACE_3);
    footer.add_css_class("leos-footer");
    let back = ui::ghost_button("Back");
    let page_label = ui::small("Step 1 of 5");
    page_label.set_hexpand(true);
    page_label.set_halign(gtk4::Align::Center);
    let next = ui::primary_button("Continue");
    footer.append(&back);
    footer.append(&page_label);
    footer.append(&next);
    sidebar.append(&ui::vertical_spacer(SPACE_4));

    let global_status = ui::small("Choose a disk to begin.");
    global_status.set_margin_start(SPACE_3);
    global_status.set_margin_end(SPACE_3);
    global_status.set_margin_bottom(SPACE_3);
    global_status.add_css_class("leos-sidebar-status");
    sidebar.append(&global_status);

    let go: Rc<dyn Fn(usize)> = {
        let stack = stack.clone();
        let current = current.clone();
        let nav_buttons = nav_buttons.clone();
        let back = back.clone();
        let next = next.clone();
        let page_label = page_label.clone();
        let footer = footer.clone();
        let refresh_review = refresh_review.clone();
        let installing = installing.clone();
        Rc::new(move |index: usize| {
            if installing.get() {
                return;
            }
            let index = index.min(STEPS.len() - 1);
            current.set(index);
            stack.set_visible_child_name(STEPS[index].0);
            for (button_index, button) in nav_buttons.borrow().iter().enumerate() {
                if button_index == index {
                    button.add_css_class("leos-nav-active");
                } else {
                    button.remove_css_class("leos-nav-active");
                }
            }
            back.set_sensitive(index > 0 && index < 5);
            next.set_visible(index < 4);
            footer.set_visible(index < 5);
            page_label.set_label(&if index < 5 {
                format!("Step {} of 5 · {}", index + 1, STEPS[index].1)
            } else {
                "Installation in progress".to_owned()
            });
            if index == 4 {
                refresh_review();
            }
        })
    };

    for (index, button) in nav_buttons.borrow().iter().enumerate() {
        let go = go.clone();
        button.connect_clicked(move |_| go(index));
    }

    back.connect_clicked({
        let go = go.clone();
        let current = current.clone();
        move |_| {
            let index = current.get();
            if index > 0 {
                go(index - 1);
            }
        }
    });

    next.connect_clicked({
        let current = current.clone();
        let go = go.clone();
        let selected = selected.clone();
        let disk_status = disk_status.clone();
        let full_name = full_name.clone();
        let username = username.clone();
        let hostname = hostname.clone();
        let password = password.clone();
        let confirm = confirm.clone();
        let account_status = account_status.clone();
        let system_status = system_status.clone();
        let timezone = timezone.clone();
        let zones = zones.clone();
        move |_| match current.get() {
            0 => go(1),
            1 => {
                if selected.borrow().is_none() {
                    disk_status.set_label("Choose one of the listed disks before continuing.");
                } else {
                    disk_status.set_label("");
                    go(2);
                }
            }
            2 => {
                match account_problem(
                    &full_name.text(),
                    &username.text(),
                    &hostname.text(),
                    &password.text(),
                    &confirm.text(),
                ) {
                    Some(problem) => account_status.set_label(&problem),
                    None => {
                        account_status.set_label("");
                        go(3);
                    }
                }
            }
            3 => {
                let zone = zones
                    .get(timezone.selected() as usize)
                    .cloned()
                    .unwrap_or_default();
                if !Path::new("/usr/share/zoneinfo").join(&zone).is_file() {
                    system_status.set_label("Choose a time zone that exists in this image.");
                } else {
                    system_status.set_label("");
                    go(4);
                }
            }
            _ => {}
        }
    });

    typed_erase.connect_changed({
        let refresh_review = refresh_review.clone();
        move |_| refresh_review()
    });

    // --- installation ------------------------------------------------------
    install_button.connect_clicked({
        let build_request = build_request.clone();
        let typed_erase = typed_erase.clone();
        let review_status = review_status.clone();
        let install_button = install_button.clone();
        let installing = installing.clone();
        let stack = stack.clone();
        let footer = footer.clone();
        let back = back.clone();
        let nav_buttons = nav_buttons.clone();
        let progress_title = progress_title.clone();
        let progress_detail = progress_detail.clone();
        let progress_bar = progress_bar.clone();
        let log_buffer = log_buffer.clone();
        let log_view = log_view.clone();
        let spinner = spinner.clone();
        let done_box = done_box.clone();
        let done_restart = done_restart.clone();
        move |_| {
            if !erase_confirmed(&typed_erase.text()) {
                review_status.set_label("Type ERASE exactly to confirm.");
                return;
            }
            let request = match build_request() {
                Ok(request) => request,
                Err(error) => {
                    review_status.set_label(&error);
                    return;
                }
            };
            let confirm_file = confirmation_path();
            if let Err(error) = write_confirmation_token(&confirm_file) {
                review_status.set_label(&error);
                return;
            }
            let backend = match InstallerBackend::system() {
                Ok(backend) => backend,
                Err(error) => {
                    let _ = std::fs::remove_file(&confirm_file);
                    review_status.set_label(&error);
                    return;
                }
            };
            let receiver = match backend.start(&request, &confirm_file) {
                Ok(receiver) => receiver,
                Err(error) => {
                    let _ = std::fs::remove_file(&confirm_file);
                    review_status.set_label(&error);
                    return;
                }
            };

            installing.set(true);
            install_button.set_sensitive(false);
            footer.set_visible(false);
            back.set_sensitive(false);
            for button in nav_buttons.borrow().iter() {
                button.set_sensitive(false);
            }
            stack.set_visible_child_name("install");
            spinner.start();
            progress_bar.set_fraction(0.0);
            progress_bar.set_text(Some("0%"));
            progress_title.set_label("Installing Mark Linux");
            progress_detail.set_label("Waiting for the installation engine…");
            done_box.set_visible(false);
            log_buffer.set_text("");

            let tick_installing = installing.clone();
            let tick_progress_title = progress_title.clone();
            let tick_progress_detail = progress_detail.clone();
            let tick_progress_bar = progress_bar.clone();
            let tick_log_buffer = log_buffer.clone();
            let tick_log_view = log_view.clone();
            let tick_spinner = spinner.clone();
            let tick_done_box = done_box.clone();
            let tick_done_restart = done_restart.clone();
            glib::timeout_add_local(Duration::from_millis(120), move || {
                loop {
                    match receiver.try_recv() {
                        Ok(InstallEvent::Progress { percent, message }) => {
                            tick_progress_bar.set_fraction(percent as f64 / 100.0);
                            tick_progress_bar.set_text(Some(&format!("{percent}%")));
                            if !message.is_empty() {
                                tick_progress_detail.set_label(&message);
                            }
                        }
                        Ok(InstallEvent::Log(line)) => {
                            if !line.trim().is_empty() {
                                let mut end = tick_log_buffer.end_iter();
                                tick_log_buffer.insert(&mut end, &format!("{line}\n"));
                                let mark = tick_log_buffer.create_mark(
                                    None,
                                    &tick_log_buffer.end_iter(),
                                    false,
                                );
                                tick_log_view.scroll_mark_onscreen(&mark);
                            }
                        }
                        Ok(InstallEvent::Finished { success, detail }) => {
                            tick_spinner.stop();
                            tick_installing.set(false);
                            tick_done_box.set_visible(true);
                            if success {
                                tick_progress_bar.set_fraction(1.0);
                                tick_progress_bar.set_text(Some("100%"));
                                tick_progress_title.set_label("Installation complete");
                                tick_progress_detail.set_label(
                                    "Mark Linux is installed. Restart the computer to start it.",
                                );
                                tick_done_restart.set_visible(true);
                            } else {
                                tick_progress_title.set_label("Installation failed");
                                tick_progress_detail.set_label(&detail);
                                tick_done_restart.set_visible(false);
                            }
                            return glib::ControlFlow::Break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            tick_spinner.stop();
                            tick_installing.set(false);
                            tick_done_box.set_visible(true);
                            tick_progress_title.set_label("Installation stopped");
                            tick_progress_detail
                                .set_label("The installer engine ended without a final status.");
                            return glib::ControlFlow::Break;
                        }
                    }
                }
                glib::ControlFlow::Continue
            });
        }
    });

    done_close.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });
    done_restart.connect_clicked({
        let done_restart = done_restart.clone();
        let progress_detail = progress_detail.clone();
        move |_| {
            done_restart.set_sensitive(false);
            match Command::new("pkexec").args(["systemctl", "reboot"]).spawn() {
                Ok(_) => progress_detail.set_label("Restart requested."),
                Err(error) => {
                    progress_detail.set_label(&format!("Could not restart: {error}"));
                    done_restart.set_sensitive(true);
                }
            }
        }
    });

    window.connect_close_request({
        let installing = installing.clone();
        move |_| {
            if installing.get() {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    });

    // --- assemble ----------------------------------------------------------
    right.append(&stack);
    right.append(&footer);
    root.append(&right);
    window.set_child(Some(&root));

    refresh_disks();
    go(0);
    window.present();
}
