//! LEOS Notification Center — reads and controls the real mako history.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Application, ApplicationWindow, Box as GtkBox, Image, Picture};
use leos_design::widgets as ui;
use leos_notification_center::{MakoClient, Notification};

const APP_ID: &str = "com.marklinux.notifications";

fn main() {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        leos_design::theme::install();
    });
    app.connect_activate(build_ui);
    app.run();
}

fn time_label(notification: &Notification) -> String {
    let Some(seconds) = notification.time else {
        return String::new();
    };
    match glib::DateTime::from_unix_local(seconds) {
        Ok(datetime) => datetime
            .format("%H:%M")
            .map(|value| value.to_string())
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

fn icon_widget(notification: &Notification) -> gtk4::Widget {
    if let Some(icon) = &notification.icon {
        if icon.starts_with('/') && std::path::Path::new(icon).is_file() {
            let picture = Picture::for_filename(icon);
            picture.set_content_fit(gtk4::ContentFit::Contain);
            picture.set_size_request(28, 28);
            return picture.upcast();
        }
        if !icon.is_empty() {
            let image = Image::from_icon_name(icon);
            image.set_pixel_size(24);
            return image.upcast();
        }
    }
    let fallback = Image::from_icon_name("dialog-information-symbolic");
    fallback.set_pixel_size(24);
    fallback.upcast()
}

fn notification_card(notification: &Notification, client: &MakoClient) -> GtkBox {
    let card = ui::vbox(8);
    card.add_css_class("leos-notification");
    if notification.is_critical() {
        card.add_css_class("leos-notification-unread");
    }

    let header = ui::hbox(8);
    header.append(&icon_widget(notification));
    let names = ui::vbox(1);
    names.set_hexpand(true);
    let app = ui::label(&notification.app);
    app.add_css_class("leos-row-title");
    names.append(&app);
    let stamp = time_label(notification);
    if !stamp.is_empty() {
        names.append(&ui::small(&stamp));
    }
    header.append(&names);
    if notification.is_critical() {
        header.append(&ui::badge("CRITICAL", "error"));
    } else if notification.urgency_label() == "Low" {
        header.append(&ui::badge("LOW", "info"));
    }
    card.append(&header);

    if !notification.summary.is_empty() {
        let summary = ui::label(&notification.summary);
        summary.add_css_class("leos-row-title");
        summary.set_wrap(true);
        card.append(&summary);
    }
    if !notification.body.is_empty() {
        let body = ui::label(&notification.body);
        body.add_css_class("leos-row-subtitle");
        body.set_wrap(true);
        body.set_selectable(true);
        card.append(&body);
    }

    let actions = ui::hbox(6);
    actions.set_halign(Align::End);
    if let Some(id) = notification.id {
        let dismiss = ui::ghost_button("Dismiss");
        let dismiss_client = client.clone();
        dismiss.connect_clicked(move |_| {
            let _ = dismiss_client.dismiss(id);
        });
        actions.append(&dismiss);
    }
    let copy = ui::ghost_button("Copy");
    let text = format!(
        "{}\n{}\n{}",
        notification.app, notification.summary, notification.body
    );
    copy.connect_clicked(move |button| {
        if let Some(display) = gtk4::gdk::Display::default() {
            display.clipboard().set_text(&text);
            button.set_label("Copied");
        }
    });
    actions.append(&copy);
    card.append(&actions);
    card
}

fn signature(active: &[Notification], history: &[Notification]) -> String {
    let mut value = String::new();
    for item in active.iter().chain(history.iter()) {
        value.push_str(&format!(
            "{}:{}:{}:{};",
            item.id.unwrap_or(0),
            item.summary,
            item.body,
            item.urgency
        ));
    }
    value
}

fn build_ui(app: &Application) {
    leos_design::theme::install();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Notifications")
        .default_width(780)
        .default_height(800)
        .build();
    window.add_css_class(leos_design::WINDOW_CLASS);

    let root = ui::vbox(0);
    root.add_css_class(leos_design::ROOT_CLASS);

    let header = ui::hbox(12);
    header.set_margin_top(18);
    header.set_margin_bottom(12);
    header.set_margin_start(22);
    header.set_margin_end(22);
    let title_box = ui::vbox(2);
    title_box.set_hexpand(true);
    title_box.append(&ui::h1("Notifications"));
    title_box.append(&ui::muted("Notification history from the mako daemon."));
    header.append(&title_box);

    let client = MakoClient::new();

    let restore = ui::button("Restore", "");
    let restore_client = client.clone();
    restore.connect_clicked(move |_| {
        let _ = restore_client.restore();
    });
    header.append(&restore);

    let clear = ui::button("Clear all", "leos-danger");
    let clear_client = client.clone();
    clear.connect_clicked(move |_| {
        let _ = clear_client.dismiss_all();
    });
    header.append(&clear);

    let refresh = ui::icon_button("view-refresh-symbolic", "Refresh");
    header.append(&refresh);
    root.append(&header);

    let status = ui::small("Contacting mako…");
    status.set_margin_start(22);
    status.set_margin_end(22);
    status.set_margin_bottom(8);
    root.append(&status);

    let body = ui::vbox(18);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_margin_bottom(22);

    let active_section = ui::vbox(8);
    active_section.append(&ui::section_label("Active"));
    let active_list = ui::vbox(8);
    active_section.append(&active_list);

    let history_section = ui::vbox(8);
    history_section.append(&ui::section_label("History"));
    let history_list = ui::vbox(8);
    history_section.append(&history_list);

    body.append(&active_section);
    body.append(&history_section);
    root.append(&ui::page_scroll(&body));
    window.set_child(Some(&root));

    let state = Rc::new(RefCell::new(String::new()));

    let reload: Rc<RefCell<dyn FnMut()>> = {
        let active_list = active_list.clone();
        let history_list = history_list.clone();
        let status = status.clone();
        let state = state.clone();
        let client = client.clone();
        Rc::new(RefCell::new(move || {
            let active = match client.list() {
                Ok(items) => items,
                Err(error) => {
                    status.set_label(&format!("mako unavailable: {error}"));
                    return;
                }
            };
            let history = client.history().unwrap_or_default();
            let next = signature(&active, &history);
            if *state.borrow() == next {
                return;
            }
            *state.borrow_mut() = next;

            while let Some(child) = active_list.first_child() {
                active_list.remove(&child);
            }
            while let Some(child) = history_list.first_child() {
                history_list.remove(&child);
            }

            if active.is_empty() {
                active_list.append(&ui::empty_state(
                    "preferences-system-notifications-symbolic",
                    "No active notifications",
                    "New notifications appear here while mako is running.",
                ));
            } else {
                for notification in &active {
                    active_list.append(&notification_card(notification, &client));
                }
            }

            if history.is_empty() {
                history_list.append(&ui::muted("The history buffer is empty."));
            } else {
                for notification in history.iter().take(50) {
                    history_list.append(&notification_card(notification, &client));
                }
            }
            status.set_label(&format!(
                "{} active · {} in history · mako",
                active.len(),
                history.len()
            ));
        }))
    };

    reload.borrow_mut()();

    refresh.connect_clicked({
        let reload = reload.clone();
        move |_| reload.borrow_mut()()
    });

    glib::timeout_add_local(std::time::Duration::from_millis(1500), move || {
        reload.borrow_mut()();
        glib::ControlFlow::Continue
    });

    window.present();
}
