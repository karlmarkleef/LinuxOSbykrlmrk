//! Reusable LEOS GTK4 presentation components.

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Entry, Image, Label, Orientation, Picture,
    ScrolledWindow, Separator, Switch, Widget,
};

use crate::tokens::{FONT_SMALL, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5};

/// Original Mark Linux logo installed into the Live RootFS.
pub const LOGO_PATH: &str = "/usr/share/marklinux/branding/mark-linux-original.jpg";

pub fn hbox(spacing: i32) -> GtkBox {
    GtkBox::new(Orientation::Horizontal, spacing)
}

pub fn vbox(spacing: i32) -> GtkBox {
    GtkBox::new(Orientation::Vertical, spacing)
}

pub fn label(text: &str) -> Label {
    Label::builder()
        .label(text)
        .halign(Align::Start)
        .xalign(0.0)
        .build()
}

pub fn h1(text: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-h1");
    widget
}

pub fn h2(text: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-h2");
    widget
}

pub fn h3(text: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-h3");
    widget
}

pub fn subtitle(text: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-subtitle");
    widget.set_wrap(true);
    widget
}

pub fn muted(text: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-muted");
    widget.set_wrap(true);
    widget
}

pub fn small(text: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-small");
    widget.set_wrap(true);
    widget
}

/// Brand block with the original artwork and product name.
pub fn brand_header() -> GtkBox {
    let row = hbox(SPACE_3);
    row.set_valign(Align::Center);

    let picture = Picture::for_filename(LOGO_PATH);
    picture.set_content_fit(gtk4::ContentFit::Contain);
    picture.set_size_request(38, 38);
    picture.set_can_shrink(true);
    row.append(&picture);

    let text = vbox(1);
    let name = label("Mark Linux");
    name.add_css_class("leos-brand-title");
    text.append(&name);
    let edition = label("LEOS Desktop");
    edition.add_css_class("leos-brand-subtitle");
    text.append(&edition);
    row.append(&text);
    row
}

pub fn icon(name: &str, size: i32) -> Image {
    let image = Image::from_icon_name(name);
    image.set_pixel_size(size);
    image
}

pub fn button(text: &str, class: &str) -> Button {
    let widget = Button::with_label(text);
    widget.add_css_class("leos-button");
    if !class.is_empty() {
        widget.add_css_class(class);
    }
    widget
}

pub fn primary_button(text: &str) -> Button {
    button(text, "leos-primary")
}

pub fn danger_button(text: &str) -> Button {
    button(text, "leos-danger")
}

pub fn ghost_button(text: &str) -> Button {
    button(text, "leos-ghost")
}

pub fn icon_button(icon_name: &str, tooltip: &str) -> Button {
    let widget = Button::builder().build();
    widget.add_css_class("leos-button");
    widget.add_css_class("leos-ghost");
    widget.set_tooltip_text(Some(tooltip));
    widget.set_child(Some(&icon(icon_name, 18)));
    widget
}

/// A surface card with a title and optional supporting text.
pub fn card_titled(title: &str, description: Option<&str>, content: &impl IsA<Widget>) -> GtkBox {
    let root = vbox(SPACE_3);
    root.add_css_class("leos-card");
    let heading = vbox(SPACE_1);
    let title_label = label(title);
    title_label.add_css_class("leos-card-title");
    heading.append(&title_label);
    if let Some(description) = description {
        let subtitle = label(description);
        subtitle.add_css_class("leos-card-subtitle");
        subtitle.set_wrap(true);
        heading.append(&subtitle);
    }
    root.append(&heading);
    root.append(content);
    root
}

/// A bare card used when the caller supplies its own headings.
pub fn card(content: &impl IsA<Widget>) -> GtkBox {
    let root = vbox(SPACE_3);
    root.add_css_class("leos-card");
    root.append(content);
    root
}

pub fn section_label(text: &str) -> Label {
    let widget = label(&text.to_uppercase());
    widget.add_css_class("leos-section-label");
    widget
}

pub fn badge(text: &str, kind: &str) -> Label {
    let widget = label(text);
    widget.add_css_class("leos-badge");
    if !kind.is_empty() {
        widget.add_css_class(&format!("leos-badge-{kind}"));
    }
    widget
}

/// Standard settings row: title/subtitle on the left, control on the right.
pub fn setting_row(title: &str, description: Option<&str>, control: &impl IsA<Widget>) -> GtkBox {
    let row = hbox(SPACE_4);
    row.add_css_class("leos-row");
    row.set_valign(Align::Center);

    let text = vbox(SPACE_1);
    text.set_hexpand(true);
    let title_label = label(title);
    title_label.add_css_class("leos-row-title");
    text.append(&title_label);
    if let Some(description) = description {
        let subtitle = label(description);
        subtitle.add_css_class("leos-row-subtitle");
        subtitle.set_wrap(true);
        text.append(&subtitle);
    }
    row.append(&text);

    control.set_valign(Align::Center);
    control.set_halign(Align::End);
    row.append(control);
    row
}

/// Read-only key/value row used by summary and status pages.
pub fn value_row(key: &str, value: &str) -> GtkBox {
    let row = hbox(SPACE_4);
    row.add_css_class("leos-row");
    let key_label = label(key);
    key_label.add_css_class("leos-row-subtitle");
    key_label.set_hexpand(true);
    row.append(&key_label);
    let value_label = label(value);
    value_label.add_css_class("leos-value");
    value_label.set_halign(Align::End);
    value_label.set_selectable(true);
    row.append(&value_label);
    row
}

pub fn separator() -> Separator {
    Separator::new(Orientation::Horizontal)
}

pub fn vertical_spacer(height: i32) -> GtkBox {
    let spacer = GtkBox::new(Orientation::Vertical, 0);
    spacer.set_size_request(-1, height);
    spacer
}

pub fn horizontal_spacer(width: i32) -> GtkBox {
    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_size_request(width, -1);
    spacer
}

/// Scrollable page body with consistent padding.
pub fn page_scroll(content: &impl IsA<Widget>) -> ScrolledWindow {
    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .build();
    scroller.add_css_class("leos-scroll");
    scroller.set_child(Some(content));
    scroller
}

/// Page heading used at the top of every control-center page.
pub fn page_header(title: &str, description: &str) -> GtkBox {
    let header = vbox(SPACE_1);
    header.append(&h1(title));
    header.append(&subtitle(description));
    header
}

pub fn empty_state(icon_name: &str, title: &str, body: &str) -> GtkBox {
    let root = vbox(SPACE_3);
    root.add_css_class("leos-empty");
    root.set_halign(Align::Center);
    root.set_valign(Align::Center);
    let image = icon(icon_name, 42);
    image.set_halign(Align::Center);
    root.append(&image);
    let heading = label(title);
    heading.add_css_class("leos-empty-title");
    heading.set_halign(Align::Center);
    root.append(&heading);
    let text = muted(body);
    text.set_halign(Align::Center);
    text.set_justify(gtk4::Justification::Center);
    root.append(&text);
    root
}

/// A compact labelled horizontal control, used in forms.
pub fn labelled_control(label_text: &str, control: &impl IsA<Widget>) -> GtkBox {
    let root = hbox(SPACE_4);
    root.set_valign(Align::Center);
    let text = label(label_text);
    text.add_css_class("leos-row-title");
    text.set_hexpand(true);
    root.append(&text);
    control.set_halign(Align::End);
    root.append(control);
    root
}

/// Entry with a label above it.
pub fn labelled_entry(label_text: &str, placeholder: &str) -> (GtkBox, Entry) {
    let root = vbox(SPACE_2);
    let text = label(label_text);
    text.add_css_class("leos-row-title");
    root.append(&text);
    let entry = Entry::builder().placeholder_text(placeholder).build();
    entry.add_css_class("leos-entry");
    root.append(&entry);
    (root, entry)
}

/// DropDown with a label above it.
pub fn labelled_dropdown(label_text: &str, options: &[&str]) -> (GtkBox, DropDown) {
    let root = vbox(SPACE_2);
    let text = label(label_text);
    text.add_css_class("leos-row-title");
    root.append(&text);
    let model = gtk4::StringList::new(options);
    let dropdown = DropDown::builder().model(&model).build();
    dropdown.add_css_class("leos-dropdown");
    root.append(&dropdown);
    (root, dropdown)
}

/// A settings row containing a switch.
pub fn switch_row(title: &str, description: Option<&str>, active: bool) -> (GtkBox, Switch) {
    let toggle = Switch::builder().active(active).build();
    toggle.add_css_class("leos-switch");
    let row = setting_row(title, description, &toggle);
    (row, toggle)
}

/// A neutral status dot built from a label so it needs no icon theme lookup.
pub fn status_dot(kind: &str) -> Label {
    let color = match kind {
        "ok" => "#7bd88f",
        "warn" => "#f2c14e",
        "error" => "#ff827d",
        _ => "#a2b5a7",
    };
    let dot = Label::new(Some("●"));
    dot.set_markup(&format!("<span foreground=\"{color}\">●</span>"));
    dot.set_tooltip_text(Some(match kind {
        "ok" => "Operational",
        "warn" => "Attention required",
        "error" => "Unavailable",
        _ => "Unknown",
    }));
    let _ = FONT_SMALL;
    dot
}

/// Standard gap between page sections.
pub fn section_gap() -> GtkBox {
    vertical_spacer(SPACE_5)
}

/// Small page padding helper.
pub fn page_padding(content: &impl IsA<Widget>) -> GtkBox {
    let root = vbox(0);
    root.set_margin_top(SPACE_5);
    root.set_margin_bottom(SPACE_5);
    root.set_margin_start(SPACE_5);
    root.set_margin_end(SPACE_5);
    root.append(content);
    root
}
