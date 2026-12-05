use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Entry, Label, Orientation,
    ScrolledWindow,
};
use mark_store::PacmanBackend;

const APP_ID: &str = "com.marklinux.store";

fn main() {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Mark Store")
            .default_width(900)
            .default_height(600)
            .build();

        let vbox = GtkBox::new(Orientation::Vertical, 8);
        vbox.set_margin_top(12);
        vbox.set_margin_start(12);
        vbox.set_margin_end(12);
        vbox.set_margin_bottom(12);

        let search = Entry::builder().placeholder_text("package name").build();
        vbox.append(&search.clone());

        let installed_label = Label::new(Some("Installed packages:"));
        installed_label.set_halign(gtk4::Align::Start);
        vbox.append(&installed_label);

        let installed = ScrolledWindow::new();
        installed.set_vexpand(true);
        let installed_list = Label::new(None);
        installed_list.set_halign(gtk4::Align::Start);
        installed_list.set_valign(gtk4::Align::Start);
        installed_list.set_wrap(true);
        installed.set_child(Some(&installed_list));
        vbox.append(&installed);

        let action_label = Label::new(Some("Action:"));
        action_label.set_halign(gtk4::Align::Start);
        vbox.append(&action_label);

        let package_entry = Entry::builder().placeholder_text("package name").build();
        vbox.append(&package_entry.clone());

        let result = Label::new(None);
        result.set_halign(gtk4::Align::Start);
        result.set_wrap(true);
        vbox.append(&result.clone());

        let search_button = Button::builder().label("Search").build();
        let install_button = Button::builder().label("Install").build();
        let remove_button = Button::builder().label("Remove").build();
        let info_button = Button::builder().label("Info").build();
        let refresh_button = Button::builder().label("Refresh installed").build();

        let button_row = GtkBox::new(Orientation::Horizontal, 8);
        button_row.append(&search_button);
        button_row.append(&install_button);
        button_row.append(&remove_button);
        button_row.append(&info_button);
        button_row.append(&refresh_button);
        vbox.append(&button_row);

        let search_clone = search.clone();
        let installed_list_clone = installed_list.clone();
        let result_clone = result.clone();
        search_button.connect_clicked(move |_| {
            let pattern = search_clone.text().to_string();
            let backend = PacmanBackend::new();
            match backend.search(&pattern) {
                Ok(names) => {
                    result_clone.set_text(&format!(
                        "Search results for \"{pattern}\":\n{}",
                        names.join("\n")
                    ));
                }
                Err(error) => {
                    result_clone.set_text(&format!("Search failed: {error}"));
                }
            }
        });

        let package_entry_clone = package_entry.clone();
        let result_clone = result.clone();
        install_button.connect_clicked(move |_| {
            let name = package_entry_clone.text().to_string();
            if name.is_empty() {
                result_clone.set_text("Enter a package name.");
                return;
            }
            let backend = PacmanBackend::new();
            match backend.install(&[name.clone()]) {
                Ok(output) => {
                    result_clone.set_text(&format!("Install \"{name}\" succeeded:\n{output}"));
                }
                Err(error) => {
                    result_clone.set_text(&format!("Install \"{name}\" failed: {error}"));
                }
            }
        });

        let package_entry_clone = package_entry.clone();
        let result_clone = result.clone();
        remove_button.connect_clicked(move |_| {
            let name = package_entry_clone.text().to_string();
            if name.is_empty() {
                result_clone.set_text("Enter a package name.");
                return;
            }
            let backend = PacmanBackend::new();
            match backend.remove(&[name.clone()]) {
                Ok(output) => {
                    result_clone.set_text(&format!("Remove \"{name}\" succeeded:\n{output}"));
                }
                Err(error) => {
                    result_clone.set_text(&format!("Remove \"{name}\" failed: {error}"));
                }
            }
        });

        let package_entry_clone = package_entry.clone();
        let result_clone = result.clone();
        info_button.connect_clicked(move |_| {
            let name = package_entry_clone.text().to_string();
            if name.is_empty() {
                result_clone.set_text("Enter a package name.");
                return;
            }
            let backend = PacmanBackend::new();
            match backend.info(&name) {
                Ok(info) => {
                    result_clone.set_text(&format!(
                        "Package: {}\nVersion: {}\nDescription: {}\nInstalled size: {:?}",
                        info.name,
                        info.version.unwrap_or_else(|| "unknown".to_owned()),
                        info.description.unwrap_or_else(|| "unknown".to_owned()),
                        info.installed_size
                    ));
                }
                Err(error) => {
                    result_clone.set_text(&format!("Info for \"{name}\" failed: {error}"));
                }
            }
        });

        let installed_list_clone = installed_list.clone();
        let result_clone = result.clone();
        refresh_button.connect_clicked(move |_| {
            let backend = PacmanBackend::new();
            match backend.installed() {
                Ok(names) => {
                    installed_list_clone.set_text(&format!(
                        "Installed packages ({}):\n{}",
                        names.len(),
                        names.join("\n")
                    ));
                    result_clone.set_text("Installed package list refreshed.");
                }
                Err(error) => {
                    result_clone.set_text(&format!("Refresh failed: {error}"));
                }
            }
        });

        window.set_child(Some(&vbox));
        window.present();
    });
    app.run();
}
