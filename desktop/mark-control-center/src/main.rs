//! LEOS Control Center — real system settings for Mark Linux.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Grid, Label, MessageDialog, Orientation,
    ProgressBar, ResponseType, Scale, Stack, Switch,
};
use leos_design::tokens::{Accent, SPACE_2, SPACE_3, SPACE_4, SPACE_5, ThemeMode};
use leos_design::widgets as ui;
use mark_control_center::{BlockDevice, ControlBackend, MountUsage, SystemInfo};

const APP_ID: &str = "com.marklinux.controlcenter";

fn gib(bytes: u64) -> String {
    let value = bytes as f64 / 1_073_741_824.0;
    if value >= 100.0 {
        format!("{value:.0} GiB")
    } else if value >= 10.0 {
        format!("{value:.1} GiB")
    } else {
        format!("{value:.2} GiB")
    }
}

fn status_text(result: &Result<String, String>) -> String {
    match result {
        Ok(value) if value.trim().is_empty() => "Done".to_owned(),
        Ok(value) => value.lines().next().unwrap_or("Done").to_owned(),
        Err(error) => error.clone(),
    }
}

fn set_status(label: &Label, text: &str) {
    label.set_label(text);
}

fn clear(container: &GtkBox) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

fn nav_button(icon_name: &str, text: &str) -> Button {
    let button = Button::builder().build();
    button.add_css_class("leos-nav-item");
    let row = ui::hbox(SPACE_3);
    row.set_margin_top(2);
    row.set_margin_bottom(2);
    row.append(&ui::icon(icon_name, 18));
    let label = ui::label(text);
    label.set_hexpand(true);
    row.append(&label);
    button.set_child(Some(&row));
    button
}

fn page(title: &str, description: &str) -> (gtk4::ScrolledWindow, GtkBox) {
    let body = ui::vbox(SPACE_5);
    body.set_margin_top(SPACE_5);
    body.set_margin_bottom(SPACE_5);
    body.set_margin_start(SPACE_5 + SPACE_2);
    body.set_margin_end(SPACE_5 + SPACE_2);
    body.append(&ui::page_header(title, description));
    (ui::page_scroll(&body), body)
}

fn stat_card(icon_name: &str, title: &str) -> (GtkBox, Label) {
    let content = ui::vbox(SPACE_2);
    let heading = ui::hbox(SPACE_2);
    heading.append(&ui::icon(icon_name, 18));
    let name = ui::label(title);
    name.add_css_class("leos-row-subtitle");
    heading.append(&name);
    content.append(&heading);
    let value = ui::h2("—");
    content.append(&value);
    (ui::card(&content), value)
}

fn confirm(
    window: &ApplicationWindow,
    title: &str,
    body: &str,
    accept: &str,
    action: Rc<dyn Fn()>,
) {
    let dialog = MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .text(title)
        .secondary_text(body)
        .build();
    dialog.add_button("Cancel", ResponseType::Cancel);
    dialog.add_button(accept, ResponseType::Accept);
    dialog.connect_response(move |dialog, response| {
        if response == ResponseType::Accept {
            action();
        }
        dialog.close();
    });
    dialog.present();
}

fn guarded_switch(switch: &Switch, guard: &Rc<Cell<bool>>, action: Rc<dyn Fn(bool)>) {
    let guard = guard.clone();
    switch.connect_active_notify(move |switch| {
        if guard.get() {
            return;
        }
        action(switch.is_active());
    });
}

fn guarded_scale(scale: &Scale, guard: &Rc<Cell<bool>>, action: Rc<dyn Fn(u8)>) {
    let guard = guard.clone();
    scale.connect_value_changed(move |scale| {
        if guard.get() {
            return;
        }
        action(scale.value().round().clamp(0.0, 100.0) as u8);
    });
}

fn attach_stat(grid: &Grid, card: &GtkBox, column: i32, row: i32) {
    card.set_hexpand(true);
    card.set_halign(gtk4::Align::Fill);
    grid.attach(card, column, row, 1, 1);
}

fn overview_page(
    backend: Rc<ControlBackend>,
    window: ApplicationWindow,
    status: Label,
) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Overview",
        "The live state of this Mark Linux machine, read from the running system.",
    );

    let grid = Grid::new();
    grid.set_column_spacing(SPACE_3 as u32);
    grid.set_row_spacing(SPACE_3 as u32);
    grid.set_column_homogeneous(true);
    let (wifi_card, wifi_value) = stat_card("network-wireless-symbolic", "Network");
    let (bt_card, bt_value) = stat_card("bluetooth-symbolic", "Bluetooth");
    let (audio_card, audio_value) = stat_card("audio-volume-high-symbolic", "Sound");
    let (battery_card, battery_value) = stat_card("battery-good-symbolic", "Battery");
    attach_stat(&grid, &wifi_card, 0, 0);
    attach_stat(&grid, &bt_card, 1, 0);
    attach_stat(&grid, &audio_card, 0, 1);
    attach_stat(&grid, &battery_card, 1, 1);
    body.append(&grid);

    let controls = ui::vbox(SPACE_2);
    let wifi_guard = Rc::new(Cell::new(false));
    let (wifi_row, wifi_switch) = ui::switch_row("Wi-Fi", Some("Powered by NetworkManager"), false);
    let status_for_wifi = status.clone();
    let backend_for_wifi = backend.clone();
    guarded_switch(
        &wifi_switch,
        &wifi_guard,
        Rc::new(move |enabled| {
            let message = status_text(&backend_for_wifi.set_wifi(enabled));
            set_status(&status_for_wifi, &format!("Wi-Fi: {message}"));
        }),
    );
    controls.append(&wifi_row);

    let bt_guard = Rc::new(Cell::new(false));
    let (bt_row, bt_switch) = ui::switch_row("Bluetooth", Some("Powered by BlueZ"), false);
    let status_for_bt = status.clone();
    let backend_for_bt = backend.clone();
    guarded_switch(
        &bt_switch,
        &bt_guard,
        Rc::new(move |enabled| {
            let message = status_text(&backend_for_bt.set_bluetooth(enabled));
            set_status(&status_for_bt, &format!("Bluetooth: {message}"));
        }),
    );
    controls.append(&bt_row);

    let mute_guard = Rc::new(Cell::new(false));
    let (mute_row, mute_switch) = ui::switch_row(
        "Mute speakers",
        Some("Default PipeWire/PulseAudio sink"),
        false,
    );
    let status_for_mute = status.clone();
    let backend_for_mute = backend.clone();
    guarded_switch(
        &mute_switch,
        &mute_guard,
        Rc::new(move |muted| {
            let message = status_text(&backend_for_mute.set_mute(muted));
            set_status(&status_for_mute, &format!("Mute: {message}"));
        }),
    );
    controls.append(&mute_row);
    body.append(&ui::card_titled("Quick controls", None, &controls));

    let volume_box = ui::vbox(SPACE_2);
    let volume_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    volume_scale.set_draw_value(true);
    volume_scale.set_value_pos(gtk4::PositionType::Right);
    volume_scale.add_css_class("leos-scale");
    let volume_guard = Rc::new(Cell::new(false));
    let status_for_volume = status.clone();
    let backend_for_volume = backend.clone();
    guarded_scale(
        &volume_scale,
        &volume_guard,
        Rc::new(move |percent| {
            let message = status_text(&backend_for_volume.set_volume(percent));
            if !message.is_empty() {
                set_status(&status_for_volume, &format!("Volume: {message}"));
            }
        }),
    );
    volume_box.append(&ui::hbox(SPACE_2).tap(|row| {
        row.append(&ui::icon("audio-volume-medium-symbolic", 18));
        row.append(&ui::label("Output volume"));
    }));
    volume_box.append(&volume_scale);
    body.append(&ui::card_titled("Volume", None, &volume_box));

    let brightness_box = ui::vbox(SPACE_2);
    let brightness_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    brightness_scale.set_draw_value(true);
    brightness_scale.set_value_pos(gtk4::PositionType::Right);
    brightness_scale.add_css_class("leos-scale");
    let brightness_guard = Rc::new(Cell::new(false));
    let status_for_brightness = status.clone();
    let backend_for_brightness = backend.clone();
    guarded_scale(
        &brightness_scale,
        &brightness_guard,
        Rc::new(move |percent| {
            let message = status_text(&backend_for_brightness.set_brightness(percent));
            set_status(&status_for_brightness, &format!("Brightness: {message}"));
        }),
    );
    brightness_box.append(&ui::hbox(SPACE_2).tap(|row| {
        row.append(&ui::icon("display-brightness-symbolic", 18));
        row.append(&ui::label("Display brightness"));
    }));
    brightness_box.append(&brightness_scale);
    body.append(&ui::card_titled("Brightness", None, &brightness_box));

    let power_box = ui::hbox(SPACE_2);
    power_box.set_homogeneous(true);
    let lock = ui::button("Lock", "");
    let lock_status = status.clone();
    lock.connect_clicked(move |_| {
        let result = mark_power_manager::PowerBackend::new().and_then(|backend| backend.lock());
        set_status(
            &lock_status,
            &format!(
                "Lock: {}",
                match result {
                    Ok(()) => "requested".to_owned(),
                    Err(error) => error,
                }
            ),
        );
    });
    let suspend = ui::button("Suspend", "");
    let suspend_status = status.clone();
    suspend.connect_clicked(move |_| {
        let result = mark_power_manager::PowerBackend::new().and_then(|backend| backend.suspend());
        set_status(
            &suspend_status,
            &format!(
                "Suspend: {}",
                match result {
                    Ok(()) => "requested".to_owned(),
                    Err(error) => error,
                }
            ),
        );
    });
    let restart = ui::ghost_button("Restart");
    let restart_status = status.clone();
    let restart_window = window.clone();
    restart.connect_clicked(move |_| {
        let status = restart_status.clone();
        confirm(
            &restart_window,
            "Restart this computer?",
            "The session will close immediately.",
            "Restart",
            Rc::new(move || {
                let result =
                    mark_power_manager::PowerBackend::new().and_then(|backend| backend.restart());
                set_status(
                    &status,
                    &format!(
                        "Restart: {}",
                        match result {
                            Ok(()) => "requested".to_owned(),
                            Err(error) => error,
                        }
                    ),
                );
            }),
        );
    });
    let shutdown = ui::danger_button("Shut down");
    let shutdown_status = status.clone();
    let shutdown_window = window.clone();
    shutdown.connect_clicked(move |_| {
        let status = shutdown_status.clone();
        confirm(
            &shutdown_window,
            "Shut down this computer?",
            "The session will close immediately.",
            "Shut down",
            Rc::new(move || {
                let result =
                    mark_power_manager::PowerBackend::new().and_then(|backend| backend.shutdown());
                set_status(
                    &status,
                    &format!(
                        "Shutdown: {}",
                        match result {
                            Ok(()) => "requested".to_owned(),
                            Err(error) => error,
                        }
                    ),
                );
            }),
        );
    });
    power_box.append(&lock);
    power_box.append(&suspend);
    power_box.append(&restart);
    power_box.append(&shutdown);
    body.append(&ui::card_titled(
        "Power",
        Some("Session actions"),
        &power_box,
    ));

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let wifi_value = wifi_value.clone();
        let bt_value = bt_value.clone();
        let audio_value = audio_value.clone();
        let battery_value = battery_value.clone();
        let wifi_switch = wifi_switch.clone();
        let bt_switch = bt_switch.clone();
        let mute_switch = mute_switch.clone();
        let volume_scale = volume_scale.clone();
        let brightness_scale = brightness_scale.clone();
        let wifi_guard = wifi_guard.clone();
        let bt_guard = bt_guard.clone();
        let mute_guard = mute_guard.clone();
        let volume_guard = volume_guard.clone();
        let brightness_guard = brightness_guard.clone();
        Rc::new(move || {
            let wifi = backend.wifi_enabled();
            wifi_value.set_label(&match &wifi {
                Ok(true) => "On",
                Ok(false) => "Off",
                Err(_) => "Unavailable",
            });
            if let Ok(enabled) = wifi {
                wifi_guard.set(true);
                wifi_switch.set_active(enabled);
                wifi_guard.set(false);
            }

            let bluetooth = backend.bluetooth_enabled();
            bt_value.set_label(&match &bluetooth {
                Ok(true) => "On",
                Ok(false) => "Off",
                Err(_) => "Unavailable",
            });
            if let Ok(enabled) = bluetooth {
                bt_guard.set(true);
                bt_switch.set_active(enabled);
                bt_guard.set(false);
            }

            let audio = backend.audio_status().unwrap_or_default();
            audio_value.set_label(&match (audio.volume_percent, audio.muted) {
                (Some(volume), true) => {
                    format!("{volume}% muted")
                }
                (Some(volume), false) => format!("{volume}%"),
                (None, _) => "Unavailable".to_owned(),
            });
            if let Some(volume) = audio.volume_percent {
                volume_guard.set(true);
                volume_scale.set_value(volume as f64);
                volume_guard.set(false);
            }
            mute_guard.set(true);
            mute_switch.set_active(audio.muted);
            mute_guard.set(false);

            let battery = backend.battery_status();
            battery_value.set_label(&if battery.present {
                match (battery.percent, battery.charging) {
                    (Some(percent), true) => format!("{percent}% charging"),
                    (Some(percent), false) => format!("{percent}%"),
                    (None, true) => "Charging".to_owned(),
                    (None, false) => "Present".to_owned(),
                }
            } else {
                "No battery".to_owned()
            });

            if let Ok(brightness) = backend.brightness_status() {
                if let Some(percent) = brightness.percent {
                    brightness_guard.set(true);
                    brightness_scale.set_value(percent as f64);
                    brightness_guard.set(false);
                }
            }
        })
    };
    (scroller, refresh)
}

fn network_page(
    backend: Rc<ControlBackend>,
    status: Label,
) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Network",
        "NetworkManager owns the connection state. Passwords stay in saved profiles.",
    );

    let radio_guard = Rc::new(Cell::new(false));
    let (radio_row, radio_switch) = ui::switch_row("Wi-Fi radio", None, false);
    let radio_status = status.clone();
    let radio_backend = backend.clone();
    guarded_switch(
        &radio_switch,
        &radio_guard,
        Rc::new(move |enabled| {
            let message = status_text(&radio_backend.set_wifi(enabled));
            set_status(&radio_status, &format!("Wi-Fi radio: {message}"));
        }),
    );
    body.append(&ui::card(&radio_row));

    let saved_list = ui::vbox(SPACE_2);
    body.append(&ui::card_titled(
        "Saved connections",
        Some("Selecting a profile asks NetworkManager to activate it."),
        &saved_list,
    ));

    let nearby_list = ui::vbox(SPACE_2);
    body.append(&ui::card_titled(
        "Nearby Wi-Fi networks",
        Some("Networks with a saved profile can be joined here. New secured networks are joined from a terminal or the NetworkManager applet."),
        &nearby_list,
    ));

    let rescan = ui::ghost_button("Scan again");
    let rescan_status = status.clone();
    let rescan_backend = backend.clone();
    rescan.connect_clicked(move |_| {
        let _ = rescan_backend.rescan_wifi();
        set_status(&rescan_status, "Wi-Fi scan requested.");
    });
    body.append(&rescan);

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let radio_switch = radio_switch.clone();
        let radio_guard = radio_guard.clone();
        let saved_list = saved_list.clone();
        let nearby_list = nearby_list.clone();
        let status = status.clone();
        Rc::new(move || {
            if let Ok(enabled) = backend.wifi_enabled() {
                radio_guard.set(true);
                radio_switch.set_active(enabled);
                radio_guard.set(false);
            }

            clear(&saved_list);
            match backend.saved_connections() {
                Ok(connections) if !connections.is_empty() => {
                    for connection in connections {
                        let kind = if connection.kind.contains("wireless") {
                            "Wi-Fi"
                        } else {
                            "Ethernet"
                        };
                        let activate = ui::ghost_button("Activate");
                        let activate_status = status.clone();
                        let activate_backend = backend.clone();
                        let name = connection.name.clone();
                        activate.connect_clicked(move |_| {
                            let result = activate_backend.activate_connection(&name);
                            set_status(
                                &activate_status,
                                &format!("Connection: {}", status_text(&result)),
                            );
                        });
                        saved_list.append(&ui::setting_row(
                            &connection.name,
                            Some(kind),
                            &activate,
                        ));
                    }
                }
                Ok(_) => saved_list.append(&ui::muted("No saved connections.")),
                Err(error) => saved_list.append(&ui::muted(&error)),
            }

            clear(&nearby_list);
            match backend.wifi_networks() {
                Ok(networks) if !networks.is_empty() => {
                    for network in networks {
                        let security = if network.security.is_empty() {
                            "Open".to_owned()
                        } else {
                            network.security.clone()
                        };
                        let detail = format!("{security} · {}% signal", network.signal);
                        let badge = if network.active {
                            ui::badge("CONNECTED", "ok")
                        } else {
                            ui::badge("AVAILABLE", "")
                        };
                        nearby_list.append(&ui::setting_row(&network.ssid, Some(&detail), &badge));
                    }
                }
                Ok(_) => nearby_list.append(&ui::muted("No networks reported by NetworkManager.")),
                Err(error) => nearby_list.append(&ui::muted(&error)),
            }
        })
    };
    (scroller, refresh)
}

fn bluetooth_page(
    backend: Rc<ControlBackend>,
    status: Label,
) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Bluetooth",
        "BlueZ reports the adapter and known devices. Pairing is not exposed here.",
    );

    let power_guard = Rc::new(Cell::new(false));
    let (power_row, power_switch) = ui::switch_row("Bluetooth adapter", None, false);
    let power_status = status.clone();
    let power_backend = backend.clone();
    guarded_switch(
        &power_switch,
        &power_guard,
        Rc::new(move |enabled| {
            let message = status_text(&power_backend.set_bluetooth(enabled));
            set_status(&power_status, &format!("Bluetooth: {message}"));
        }),
    );
    body.append(&ui::card(&power_row));

    let devices = ui::vbox(SPACE_2);
    body.append(&ui::card_titled(
        "Known devices",
        Some("Connect or disconnect devices that are already paired."),
        &devices,
    ));

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let power_switch = power_switch.clone();
        let power_guard = power_guard.clone();
        let devices = devices.clone();
        let status = status.clone();
        Rc::new(move || {
            if let Ok(enabled) = backend.bluetooth_enabled() {
                power_guard.set(true);
                power_switch.set_active(enabled);
                power_guard.set(false);
            }
            clear(&devices);
            match backend.bluetooth_devices() {
                Ok(items) if !items.is_empty() => {
                    for device in items {
                        let action = if device.connected {
                            ui::ghost_button("Disconnect")
                        } else {
                            ui::button("Connect", "")
                        };
                        let connect = !device.connected;
                        let address = device.address.clone();
                        let action_status = status.clone();
                        let action_backend = backend.clone();
                        action.connect_clicked(move |_| {
                            let result = action_backend.set_bluetooth_device(&address, connect);
                            set_status(
                                &action_status,
                                &format!("Bluetooth device: {}", status_text(&result)),
                            );
                        });
                        devices.append(&ui::setting_row(
                            &device.name,
                            Some(&device.address),
                            &action,
                        ));
                    }
                }
                Ok(_) => devices.append(&ui::muted("No paired devices.")),
                Err(error) => devices.append(&ui::muted(&error)),
            }
        })
    };
    (scroller, refresh)
}

fn sound_page(backend: Rc<ControlBackend>, status: Label) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Sound",
        "Volume and mute are applied to the default PipeWire/PulseAudio sink.",
    );

    let sink = ui::value_row("Default output", "…");
    body.append(&ui::card(&sink));

    let volume_box = ui::vbox(SPACE_2);
    let scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk4::PositionType::Right);
    scale.add_css_class("leos-scale");
    let guard = Rc::new(Cell::new(false));
    let scale_status = status.clone();
    let scale_backend = backend.clone();
    guarded_scale(
        &scale,
        &guard,
        Rc::new(move |percent| {
            let message = status_text(&scale_backend.set_volume(percent));
            set_status(&scale_status, &format!("Volume: {message}"));
        }),
    );
    volume_box.append(&scale);
    body.append(&ui::card_titled("Output volume", None, &volume_box));

    let mute_guard = Rc::new(Cell::new(false));
    let (mute_row, mute_switch) = ui::switch_row("Mute", None, false);
    let mute_status = status.clone();
    let mute_backend = backend.clone();
    guarded_switch(
        &mute_switch,
        &mute_guard,
        Rc::new(move |muted| {
            let message = status_text(&mute_backend.set_mute(muted));
            set_status(&mute_status, &format!("Mute: {message}"));
        }),
    );
    body.append(&ui::card(&mute_row));

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let scale = scale.clone();
        let guard = guard.clone();
        let mute_switch = mute_switch.clone();
        let mute_guard = mute_guard.clone();
        let sink = sink.clone();
        Rc::new(move || {
            let audio = backend.audio_status().unwrap_or_default();
            if let Some(volume) = audio.volume_percent {
                guard.set(true);
                scale.set_value(volume as f64);
                guard.set(false);
            }
            mute_guard.set(true);
            mute_switch.set_active(audio.muted);
            mute_guard.set(false);
            if let Ok(name) = backend.audio_sink() {
                if let Some(value) = sink.last_child().and_downcast::<Label>() {
                    value.set_label(&name);
                }
            }
        })
    };
    (scroller, refresh)
}

fn display_page(
    backend: Rc<ControlBackend>,
    status: Label,
) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Display",
        "Brightness is written through brightnessctl to the kernel backlight device.",
    );

    let brightness_box = ui::vbox(SPACE_3);
    let scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk4::PositionType::Right);
    scale.add_css_class("leos-scale");
    let guard = Rc::new(Cell::new(false));
    let scale_status = status.clone();
    let scale_backend = backend.clone();
    guarded_scale(
        &scale,
        &guard,
        Rc::new(move |percent| {
            let message = status_text(&scale_backend.set_brightness(percent));
            set_status(&scale_status, &format!("Brightness: {message}"));
        }),
    );
    brightness_box.append(&scale);

    let presets = ui::hbox(SPACE_2);
    for percent in [25u8, 50, 75, 100] {
        let button = ui::ghost_button(&format!("{percent}%"));
        let preset_backend = backend.clone();
        let preset_status = status.clone();
        button.connect_clicked(move |_| {
            let message = status_text(&preset_backend.set_brightness(percent));
            set_status(&preset_status, &format!("Brightness: {message}"));
        });
        presets.append(&button);
    }
    brightness_box.append(&presets);
    body.append(&ui::card_titled(
        "Brightness",
        Some("Presets and the slider both use the real backlight device."),
        &brightness_box,
    ));

    let note = ui::vbox(SPACE_2);
    note.append(&ui::value_row("Compositor", "Hyprland"));
    note.append(&ui::value_row(
        "Scaling",
        "Configured in ~/.config/hypr/hyprland.lua",
    ));
    body.append(&ui::card_titled("Compositor", None, &note));

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let scale = scale.clone();
        let guard = guard.clone();
        let status = status.clone();
        Rc::new(move || match backend.brightness_status() {
            Ok(brightness) => {
                if let Some(percent) = brightness.percent {
                    guard.set(true);
                    scale.set_value(percent as f64);
                    guard.set(false);
                }
            }
            Err(error) => set_status(&status, &format!("Brightness: {error}")),
        })
    };
    (scroller, refresh)
}

fn storage_page(backend: Rc<ControlBackend>) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Storage",
        "Mounted filesystems and physical disks, read from df and lsblk.",
    );

    let mounts = ui::vbox(SPACE_3);
    body.append(&mounts);
    let disks = ui::vbox(SPACE_2);
    body.append(&ui::card_titled("Physical disks", None, &disks));
    body.append(&ui::muted(
        "Partitioning, snapshots, and encryption are deliberately not exposed in Control Center.",
    ));

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let mounts = mounts.clone();
        let disks = disks.clone();
        Rc::new(move || {
            clear(&mounts);
            match backend.mount_usage() {
                Ok(items) if !items.is_empty() => {
                    for usage in items {
                        mounts.append(&mount_card(&usage));
                    }
                }
                Ok(_) => mounts.append(&ui::muted("No filesystem usage reported.")),
                Err(error) => mounts.append(&ui::muted(&error)),
            }

            clear(&disks);
            match backend.block_devices() {
                Ok(items) if !items.is_empty() => {
                    for device in items {
                        disks.append(&device_row(&device));
                    }
                }
                Ok(_) => disks.append(&ui::muted("No block devices reported.")),
                Err(error) => disks.append(&ui::muted(&error)),
            }
        })
    };
    (scroller, refresh)
}

fn mount_card(usage: &MountUsage) -> GtkBox {
    let content = ui::vbox(SPACE_2);
    let bar = ProgressBar::new();
    bar.set_show_text(true);
    bar.set_fraction(usage.used_percent().unwrap_or(0) as f64 / 100.0);
    bar.set_text(Some(&format!(
        "{} used of {}",
        gib(usage.used),
        gib(usage.total)
    )));
    content.append(&bar);
    content.append(&ui::value_row("Device", &usage.source));
    content.append(&ui::value_row("Filesystem", &usage.filesystem));
    content.append(&ui::value_row("Free", &gib(usage.available)));
    ui::card_titled(&usage.mount, None, &content)
}

fn device_row(device: &BlockDevice) -> GtkBox {
    let model = if device.model.trim().is_empty() {
        "Physical disk".to_owned()
    } else {
        device.model.clone()
    };
    ui::setting_row(
        &model,
        Some(&format!("{} · {}", device.name, gib(device.size))),
        &ui::badge(&device.kind.to_uppercase(), ""),
    )
}

fn power_page(
    backend: Rc<ControlBackend>,
    window: ApplicationWindow,
    status: Label,
) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Power",
        "Battery state from the kernel; profile selection through power-profiles-daemon.",
    );

    let battery = ui::vbox(SPACE_2);
    body.append(&ui::card_titled("Battery", None, &battery));

    let profile_box = ui::vbox(SPACE_2);
    let profile_label = ui::muted("…");
    let profile_guard = Rc::new(Cell::new(false));
    let profile_dropdown =
        gtk4::DropDown::from_strings(&["power-saver", "balanced", "performance"]);
    profile_dropdown.add_css_class("leos-dropdown");
    profile_box.append(&profile_label);
    profile_box.append(&profile_dropdown);
    body.append(&ui::card_titled(
        "Power profile",
        Some("Requires power-profiles-daemon."),
        &profile_box,
    ));

    let profile_status = status.clone();
    let profile_backend = backend.clone();
    let profile_guard_for_change = profile_guard.clone();
    let profile_dropdown_for_change = profile_dropdown.clone();
    profile_dropdown.connect_selected_notify(move |_| {
        if profile_guard_for_change.get() {
            return;
        }
        let choices = ["power-saver", "balanced", "performance"];
        let index = profile_dropdown_for_change.selected() as usize;
        if let Some(profile) = choices.get(index) {
            let message = status_text(&profile_backend.set_power_profile(profile));
            set_status(&profile_status, &format!("Power profile: {message}"));
        }
    });

    let actions = ui::hbox(SPACE_2);
    actions.set_homogeneous(true);
    let lock = ui::button("Lock", "");
    let lock_status = status.clone();
    lock.connect_clicked(move |_| {
        let result = mark_power_manager::PowerBackend::new().and_then(|backend| backend.lock());
        set_status(
            &lock_status,
            &format!(
                "Lock: {}",
                match result {
                    Ok(()) => "requested".to_owned(),
                    Err(error) => error,
                }
            ),
        );
    });
    let suspend = ui::button("Suspend", "");
    let suspend_status = status.clone();
    suspend.connect_clicked(move |_| {
        let result = mark_power_manager::PowerBackend::new().and_then(|backend| backend.suspend());
        set_status(
            &suspend_status,
            &format!(
                "Suspend: {}",
                match result {
                    Ok(()) => "requested".to_owned(),
                    Err(error) => error,
                }
            ),
        );
    });
    let restart = ui::ghost_button("Restart");
    let restart_status = status.clone();
    let restart_window = window.clone();
    restart.connect_clicked(move |_| {
        let status = restart_status.clone();
        confirm(
            &restart_window,
            "Restart this computer?",
            "The session will close immediately.",
            "Restart",
            Rc::new(move || {
                let result =
                    mark_power_manager::PowerBackend::new().and_then(|backend| backend.restart());
                set_status(
                    &status,
                    &format!(
                        "Restart: {}",
                        match result {
                            Ok(()) => "requested".to_owned(),
                            Err(error) => error,
                        }
                    ),
                );
            }),
        );
    });
    let shutdown = ui::danger_button("Shut down");
    let shutdown_status = status.clone();
    let shutdown_window = window.clone();
    shutdown.connect_clicked(move |_| {
        let status = shutdown_status.clone();
        confirm(
            &shutdown_window,
            "Shut down this computer?",
            "The session will close immediately.",
            "Shut down",
            Rc::new(move || {
                let result =
                    mark_power_manager::PowerBackend::new().and_then(|backend| backend.shutdown());
                set_status(
                    &status,
                    &format!(
                        "Shutdown: {}",
                        match result {
                            Ok(()) => "requested".to_owned(),
                            Err(error) => error,
                        }
                    ),
                );
            }),
        );
    });
    actions.append(&lock);
    actions.append(&suspend);
    actions.append(&restart);
    actions.append(&shutdown);
    body.append(&ui::card_titled("Session", None, &actions));

    let refresh: Rc<dyn Fn()> = {
        let backend = backend.clone();
        let battery = battery.clone();
        let profile_label = profile_label.clone();
        let profile_dropdown = profile_dropdown.clone();
        let profile_guard = profile_guard.clone();
        Rc::new(move || {
            clear(&battery);
            let status = backend.battery_status();
            if status.present {
                battery.append(&ui::value_row(
                    "Charge",
                    &status
                        .percent
                        .map(|percent| format!("{percent}%"))
                        .unwrap_or_else(|| "Unknown".to_owned()),
                ));
                battery.append(&ui::value_row(
                    "State",
                    if status.charging {
                        "Charging"
                    } else {
                        "Discharging"
                    },
                ));
            } else {
                battery.append(&ui::muted("No battery detected on this machine."));
            }

            match backend.power_profile() {
                Ok(profile) => {
                    profile_label.set_label(&format!("Active profile: {profile}"));
                    let index = match profile.trim() {
                        "power-saver" => 0,
                        "performance" => 2,
                        _ => 1,
                    };
                    profile_guard.set(true);
                    profile_dropdown.set_selected(index);
                    profile_guard.set(false);
                    profile_dropdown.set_sensitive(true);
                }
                Err(_) => {
                    profile_label
                        .set_label("power-profiles-daemon is not available on this system.");
                    profile_dropdown.set_sensitive(false);
                }
            }
        })
    };
    (scroller, refresh)
}

fn appearance_page(status: Label) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "Appearance",
        "LEOS tokens drive GTK, Waybar, mako, and Hyprland from one palette.",
    );

    let current = leos_design::theme::load();
    let (mode_box, mode_dropdown) = ui::labelled_dropdown("Theme", &["Dark", "Light"]);
    mode_dropdown.set_selected(if current.mode == ThemeMode::Dark {
        0
    } else {
        1
    });
    body.append(&ui::card(&mode_box));

    let (accent_box, accent_dropdown) = ui::labelled_dropdown(
        "Accent",
        &["Mark Lime", "Shirt Blue", "Glass Teal", "Warm Rose"],
    );
    accent_dropdown.set_selected(match current.accent {
        Accent::Lime => 0,
        Accent::Blue => 1,
        Accent::Teal => 2,
        Accent::Rose => 3,
    });
    body.append(&ui::card(&accent_box));

    let apply = ui::primary_button("Apply appearance");
    let apply_status = status.clone();
    let mode_dropdown_apply = mode_dropdown.clone();
    let accent_dropdown_apply = accent_dropdown.clone();
    apply.connect_clicked(move |_| {
        let mode = if mode_dropdown_apply.selected() == 0 {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let accent = match accent_dropdown_apply.selected() {
            1 => Accent::Blue,
            2 => Accent::Teal,
            3 => Accent::Rose,
            _ => Accent::Lime,
        };
        let theme = leos_design::theme::Theme::new(mode, accent);
        let save = leos_design::theme::save(theme);
        leos_design::theme::apply(theme);
        let results = leos_design::integration::apply_shell_theme(theme);
        let failures: Vec<String> = results
            .iter()
            .filter_map(|(surface, result)| {
                result
                    .as_ref()
                    .err()
                    .map(|error| format!("{surface}: {error}"))
            })
            .collect();
        let message = if failures.is_empty() {
            "Appearance updated in GTK, Waybar, mako, and Hyprland.".to_owned()
        } else {
            format!(
                "GTK updated. Shell surfaces not changed: {}",
                failures.join("; ")
            )
        };
        let message = match save {
            Ok(()) => message,
            Err(error) => format!("{message} (preference not saved: {error})"),
        };
        set_status(&apply_status, &message);
    });
    body.append(&apply);

    let details = ui::vbox(SPACE_2);
    details.append(&ui::value_row(
        "Design source",
        "Original Mark Linux artwork",
    ));
    details.append(&ui::value_row("Logo", ui::LOGO_PATH));
    body.append(&ui::card_titled("About LEOS", None, &details));

    (scroller, Rc::new(|| {}))
}

fn system_page(info: SystemInfo) -> (gtk4::ScrolledWindow, Rc<dyn Fn()>) {
    let (scroller, body) = page(
        "System",
        "Read-only identity and session information for this machine.",
    );

    let identity = ui::vbox(SPACE_2);
    identity.append(&ui::value_row("Operating system", &info.os));
    identity.append(&ui::value_row("Kernel", &info.kernel));
    identity.append(&ui::value_row("Hostname", &info.hostname));
    identity.append(&ui::value_row("Desktop", &info.desktop));
    let uptime_value = ui::label(&info.uptime);
    uptime_value.add_css_class("leos-value");
    identity.append(&ui::setting_row("Uptime", None, &uptime_value));
    body.append(&ui::card_titled("This system", None, &identity));

    let about = ui::vbox(SPACE_2);
    about.append(&ui::subtitle(
        "Mark Linux pairs an Arch Linux base with the LEOS desktop: Hyprland, Waybar, mako, and a consistent Rust application suite.",
    ));
    about.append(&ui::value_row("Control Center", "mark-control-center"));
    about.append(&ui::value_row("Design system", "leos-design"));
    body.append(&ui::card_titled("About Mark Linux", None, &about));

    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        let latest = mark_control_center::system_info();
        uptime_value.set_label(&latest.uptime);
    });
    (scroller, refresh)
}

/// Small extension so a box can be built and immediately appended.
trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self;
}

impl Tap for GtkBox {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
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
        .title("Mark Control Center")
        .default_width(1180)
        .default_height(800)
        .build();
    window.add_css_class(leos_design::WINDOW_CLASS);

    let root = ui::hbox(0);
    root.add_css_class(leos_design::ROOT_CLASS);

    let sidebar = ui::vbox(SPACE_2);
    sidebar.add_css_class("leos-sidebar");
    sidebar.set_size_request(238, -1);

    let brand = ui::brand_header();
    brand.set_margin_top(SPACE_4);
    brand.set_margin_bottom(SPACE_4);
    brand.set_margin_start(SPACE_3);
    brand.set_margin_end(SPACE_3);
    sidebar.append(&brand);

    let status = ui::small("Ready");
    status.set_margin_start(SPACE_3);
    status.set_margin_end(SPACE_3);
    status.set_margin_bottom(SPACE_3);
    status.add_css_class("leos-sidebar-status");

    let stack = Stack::new();
    stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    stack.set_transition_duration(160);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let backend = Rc::new(ControlBackend::new());
    let pages: Vec<(&str, &str, gtk4::ScrolledWindow, Rc<dyn Fn()>)> = vec![
        {
            let (page, refresh) = overview_page(backend.clone(), window.clone(), status.clone());
            ("overview", "Overview", page, refresh)
        },
        {
            let (page, refresh) = network_page(backend.clone(), status.clone());
            ("network", "Network", page, refresh)
        },
        {
            let (page, refresh) = bluetooth_page(backend.clone(), status.clone());
            ("bluetooth", "Bluetooth", page, refresh)
        },
        {
            let (page, refresh) = sound_page(backend.clone(), status.clone());
            ("sound", "Sound", page, refresh)
        },
        {
            let (page, refresh) = display_page(backend.clone(), status.clone());
            ("display", "Display", page, refresh)
        },
        {
            let (page, refresh) = storage_page(backend.clone());
            ("storage", "Storage", page, refresh)
        },
        {
            let (page, refresh) = power_page(backend.clone(), window.clone(), status.clone());
            ("power", "Power", page, refresh)
        },
        {
            let (page, refresh) = appearance_page(status.clone());
            ("appearance", "Appearance", page, refresh)
        },
        {
            let (page, refresh) = system_page(mark_control_center::system_info());
            ("system", "System", page, refresh)
        },
    ];

    let nav_items: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let refreshers: Rc<HashMap<String, Rc<dyn Fn()>>> = Rc::new(
        pages
            .iter()
            .map(|(name, _, _, refresh)| ((*name).to_owned(), refresh.clone()))
            .collect(),
    );

    for (name, title, page, _) in &pages {
        stack.add_titled(page, Some(name), title);
    }

    let icons: &[(&str, &str)] = &[
        ("overview", "view-grid-symbolic"),
        ("network", "network-wireless-symbolic"),
        ("bluetooth", "bluetooth-symbolic"),
        ("sound", "audio-volume-high-symbolic"),
        ("display", "video-display-symbolic"),
        ("storage", "drive-harddisk-symbolic"),
        ("power", "battery-good-symbolic"),
        ("appearance", "applications-graphics-symbolic"),
        ("system", "computer-symbolic"),
    ];

    let show_page: Rc<dyn Fn(&str)> = {
        let stack = stack.clone();
        let nav_items = nav_items.clone();
        let refreshers = refreshers.clone();
        Rc::new(move |name: &str| {
            stack.set_visible_child_name(name);
            for (item_name, button) in nav_items.borrow().iter() {
                if item_name == name {
                    button.add_css_class("leos-nav-active");
                } else {
                    button.remove_css_class("leos-nav-active");
                }
            }
            if let Some(refresh) = refreshers.get(name) {
                refresh();
            }
        })
    };

    sidebar.append(&ui::section_label("System"));
    for (name, icon_name) in icons {
        let Some((_, title, _, _)) = pages.iter().find(|(page_name, _, _, _)| page_name == name)
        else {
            continue;
        };
        let button = nav_button(icon_name, title);
        let show = show_page.clone();
        let page_name = (*name).to_owned();
        button.connect_clicked(move |_| show(&page_name));
        nav_items
            .borrow_mut()
            .push(((*name).to_owned(), button.clone()));
        sidebar.append(&button);
    }

    sidebar.append(&ui::vertical_spacer(SPACE_4));
    let theme_toggle = ui::ghost_button("Switch theme");
    let theme_status = status.clone();
    theme_toggle.connect_clicked(move |button| {
        let current = leos_design::theme::load();
        let next = if current.mode == ThemeMode::Dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        let theme = current.with_mode(next);
        let save = leos_design::theme::save(theme);
        leos_design::theme::apply(theme);
        let results = leos_design::integration::apply_shell_theme(theme);
        let failures = results.iter().filter(|(_, result)| result.is_err()).count();
        button.set_label(if next == ThemeMode::Dark {
            "Switch to light"
        } else {
            "Switch to dark"
        });
        let message = if failures == 0 {
            format!("Theme is now {}.", next.as_str())
        } else {
            format!(
                "Theme is now {}; {failures} shell surface(s) could not reload.",
                next.as_str()
            )
        };
        set_status(
            &theme_status,
            &match save {
                Ok(()) => message,
                Err(error) => format!("{message} Preference not saved: {error}"),
            },
        );
    });
    sidebar.append(&theme_toggle);
    sidebar.append(&status);

    root.append(&sidebar);
    root.append(&stack);
    window.set_child(Some(&root));

    show_page("overview");
    theme_toggle.set_label(if leos_design::theme::load().mode == ThemeMode::Dark {
        "Switch to light"
    } else {
        "Switch to dark"
    });

    let tick_stack = stack.clone();
    let tick_refreshers = refreshers.clone();
    glib::timeout_add_seconds_local(10, move || {
        if let Some(name) = tick_stack.visible_child_name() {
            if let Some(refresh) = tick_refreshers.get(name.as_str()) {
                refresh();
            }
        }
        glib::ControlFlow::Continue
    });

    window.present();
}
