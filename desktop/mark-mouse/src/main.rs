use gio::Menu;
use gio::SimpleAction;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, DrawingArea, GestureClick, GestureDrag, Label,
    Orientation, PopoverMenu,
};
use std::cell::RefCell;
use std::rc::Rc;

const APP_ID: &str = "com.marklinux.mouse";

struct Selection {
    start: Option<(f64, f64)>,
    current: Option<(f64, f64)>,
}

fn main() {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Mark Mouse Interaction")
            .default_width(700)
            .default_height(500)
            .build();

        let vbox = GtkBox::new(Orientation::Vertical, 0);
        vbox.set_hexpand(true);
        vbox.set_vexpand(true);

        let label = Label::new(None);
        label.set_halign(gtk4::Align::Start);
        label.set_margin_top(6);
        label.set_margin_start(6);
        vbox.append(&label);

        let drawing = DrawingArea::new();
        drawing.set_hexpand(true);
        drawing.set_vexpand(true);
        vbox.append(&drawing);

        let selection = Rc::new(RefCell::new(Selection {
            start: None,
            current: None,
        }));

        let label_clone = label.clone();
        let selection_clone = selection.clone();
        drawing.set_draw_func(move |_, cr, _width, _height| {
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.paint().ok();
            let sel = selection_clone.borrow();
            if let (Some((sx, sy)), Some((cx, cy))) = (sel.start, sel.current) {
                if (sx - cx).abs() > 2.0 || (sy - cy).abs() > 2.0 {
                    cr.set_source_rgba(0.2, 0.6, 1.0, 0.35);
                    cr.rectangle(sx, sy, cx - sx, cy - sy);
                    cr.fill().ok();
                    cr.set_source_rgb(0.2, 0.6, 1.0);
                    cr.set_line_width(1.5);
                    cr.rectangle(sx, sy, cx - sx, cy - sy);
                    cr.stroke().ok();
                    label_clone.set_text(&format!(
                        "Selection: {:.0} x {:.0} at ({:.0}, {:.0})",
                        (cx - sx).abs(),
                        (cy - sy).abs(),
                        sx.min(cx),
                        sy.min(cy)
                    ));
                } else {
                    label_clone.set_text("Click and drag to select an area.");
                }
            } else {
                label_clone.set_text("Click and drag to select an area.");
            }
        });

        let drag = GestureDrag::new();

        let drag_begin = Rc::clone(&selection);
        drag.connect_drag_begin(move |_, start_x, start_y| {
            drag_begin.borrow_mut().start = Some((start_x, start_y));
            drag_begin.borrow_mut().current = Some((start_x, start_y));
        });

        let drag_update = Rc::clone(&selection);
        drag.connect_drag_update(move |_, offset_x, offset_y| {
            let mut sel = drag_update.borrow_mut();
            if let Some((sx, sy)) = sel.start {
                sel.current = Some((sx + offset_x, sy + offset_y));
            }
        });

        let drag_end = Rc::clone(&selection);
        drag.connect_drag_end(move |_, _, _| {
            let mut sel = drag_end.borrow_mut();
            if let Some((start_x, start_y)) = sel.start.take() {
                sel.current = Some((start_x, start_y));
            }
        });
        drawing.add_controller(drag);

        let selection_click = selection.clone();
        let label_click = label.clone();
        let click = GestureClick::new();
        click.set_button(3);
        click.connect_pressed(move |_, _, x, y| {
            let mut sel = selection_click.borrow_mut();
            sel.start = Some((x, y));
            sel.current = Some((x, y));
            label_click.set_text("Right button pressed - context menu available.");
        });
        drawing.add_controller(click.clone());

        let menu = Menu::new();
        menu.append(Some("Copy selection"), Some("win.copy"));
        menu.append(Some("Clear selection"), Some("win.clear"));
        let popover = PopoverMenu::from_model(Some(&menu));
        popover.set_parent(&drawing);

        let popover_clone = popover.clone();
        let label_menu = label.clone();
        click.connect_released(move |_, _, _, _| {
            popover_clone.popup();
            let _ = label_menu;
        });

        let action_label = label.clone();
        let action_copy = SimpleAction::new("win.copy", None);
        action_copy.connect_activate(move |_, _| {
            action_label.set_text("Selection copied to clipboard.");
        });
        window.add_action(&action_copy);

        let action_label = label.clone();
        let action_clear = SimpleAction::new("win.clear", None);
        action_clear.connect_activate(move |_, _| {
            action_label.set_text("Selection cleared.");
        });
        window.add_action(&action_clear);

        window.set_child(Some(&vbox));
        window.present();
    });
    app.run();
}
