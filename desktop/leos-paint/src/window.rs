//! Paint window implementation (pure GTK4 with Cairo canvas)

use cairo::{Format, ImageSurface};
use gtk4::cairo::Context;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, Application, ApplicationWindow, Box, Button, ColorButton, DrawingArea,
    EventControllerScroll, EventControllerScrollFlags, FileDialog, FileFilter, GestureClick,
    GestureDrag, HeaderBar, Label, Orientation, Scale, ScrolledWindow, Separator,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tool {
    #[default]
    Pencil,
    Brush,
    Eraser,
    Line,
    Rectangle,
    Ellipse,
    Fill,
    ColorPicker,
    Text,
    Selection,
}

struct PaintWindowInner {
    drawing_area: RefCell<Option<DrawingArea>>,
    scrolled_window: RefCell<Option<ScrolledWindow>>,
    status_label: RefCell<Option<Label>>,
    zoom_label: RefCell<Option<Label>>,
    tool_label: RefCell<Option<Label>>,

    surface: RefCell<Option<ImageSurface>>,
    tool: RefCell<Tool>,
    foreground_color: RefCell<[f64; 4]>,
    background_color: RefCell<[f64; 4]>,
    brush_size: RefCell<f64>,
    last_point: RefCell<Option<(f64, f64)>>,
    zoom: RefCell<f64>,
    file_path: RefCell<Option<PathBuf>>,
    is_modified: RefCell<bool>,
    undo_stack: RefCell<Vec<ImageSurface>>,
    redo_stack: RefCell<Vec<ImageSurface>>,
}

impl Default for PaintWindowInner {
    fn default() -> Self {
        Self {
            drawing_area: RefCell::new(None),
            scrolled_window: RefCell::new(None),
            status_label: RefCell::new(None),
            zoom_label: RefCell::new(None),
            tool_label: RefCell::new(None),
            surface: RefCell::new(None),
            tool: RefCell::new(Tool::default()),
            foreground_color: RefCell::new([0.0, 0.0, 0.0, 1.0]),
            background_color: RefCell::new([1.0, 1.0, 1.0, 1.0]),
            brush_size: RefCell::new(5.0),
            last_point: RefCell::new(None),
            zoom: RefCell::new(1.0),
            file_path: RefCell::new(None),
            is_modified: RefCell::new(false),
            undo_stack: RefCell::new(Vec::new()),
            redo_stack: RefCell::new(Vec::new()),
        }
    }
}

impl PaintWindowInner {
    fn init_canvas(&self) {
        let surface = ImageSurface::create(Format::ARgb32, 1920, 1080).unwrap();
        let cr = Context::new(&surface).unwrap();
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        cr.paint().unwrap();
        self.surface.replace(Some(surface));
        self.push_undo();
    }

    fn push_undo(&self) {
        if let Some(surface) = self.surface.borrow().as_ref() {
            let copy =
                ImageSurface::create(Format::ARgb32, surface.width(), surface.height()).unwrap();
            let cr = Context::new(&copy).unwrap();
            cr.set_source_surface(surface, 0.0, 0.0).unwrap();
            cr.paint().unwrap();
            self.undo_stack.borrow_mut().push(copy);
            self.redo_stack.borrow_mut().clear();
        }
    }

    fn draw_canvas(&self, cr: &Context, _width: i32, _height: i32) {
        if let Some(surface) = self.surface.borrow().as_ref() {
            cr.save().unwrap();
            let zoom = *self.zoom.borrow();
            cr.scale(zoom, zoom);
            cr.set_source_surface(surface, 0.0, 0.0).unwrap();
            cr.paint().unwrap();
            cr.restore().unwrap();
        } else {
            // Draw white background
            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
            cr.paint().unwrap();
        }
    }

    fn handle_press(&self, _n_press: i32, x: f64, y: f64) {
        let zoom = *self.zoom.borrow();
        let canvas_x = x / zoom;
        let canvas_y = y / zoom;

        *self.last_point.borrow_mut() = Some((canvas_x, canvas_y));
        self.is_modified.replace(true);

        // Save current state for undo
        self.push_undo();

        if let Some(surface) = self.surface.borrow().as_ref() {
            let cr = Context::new(surface).unwrap();
            let tool = *self.tool.borrow();
            let color = *self.foreground_color.borrow();
            let bg_color = *self.background_color.borrow();
            let brush_size = *self.brush_size.borrow();

            cr.set_line_width(brush_size);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);

            match tool {
                Tool::Pencil | Tool::Brush => {
                    cr.set_source_rgba(color[0], color[1], color[2], color[3]);
                    cr.move_to(canvas_x, canvas_y);
                }
                Tool::Eraser => {
                    cr.set_source_rgba(bg_color[0], bg_color[1], bg_color[2], bg_color[3]);
                    cr.set_line_width(brush_size * 3.0);
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.move_to(canvas_x, canvas_y);
                }
                Tool::Line | Tool::Rectangle | Tool::Ellipse => {
                    // Will be drawn on drag end
                }
                Tool::Fill => {
                    // TODO: Implement flood fill
                }
                Tool::ColorPicker => {
                    // TODO: Implement color picker
                }
                _ => {}
            }
        }
        if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
            drawing_area.queue_draw();
        }
    }

    fn handle_drag_begin(&self, x: f64, y: f64) {
        let zoom = *self.zoom.borrow();
        let canvas_x = x / zoom;
        let canvas_y = y / zoom;
        *self.last_point.borrow_mut() = Some((canvas_x, canvas_y));
    }

    fn handle_drag_update(&self, x: f64, y: f64) {
        let zoom = *self.zoom.borrow();
        let canvas_x = x / zoom;
        let canvas_y = y / zoom;

        if let Some(surface) = self.surface.borrow().as_ref() {
            let cr = Context::new(surface).unwrap();
            let tool = *self.tool.borrow();
            let color = *self.foreground_color.borrow();
            let bg_color = *self.background_color.borrow();
            let brush_size = *self.brush_size.borrow();

            if let Some(last) = *self.last_point.borrow() {
                cr.set_line_width(brush_size);
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_join(cairo::LineJoin::Round);

                match tool {
                    Tool::Pencil | Tool::Brush => {
                        cr.set_source_rgba(color[0], color[1], color[2], color[3]);
                        cr.move_to(last.0, last.1);
                        cr.line_to(canvas_x, canvas_y);
                        cr.stroke().unwrap();
                    }
                    Tool::Eraser => {
                        cr.set_source_rgba(bg_color[0], bg_color[1], bg_color[2], bg_color[3]);
                        cr.set_line_width(brush_size * 3.0);
                        cr.set_line_cap(cairo::LineCap::Round);
                        cr.move_to(last.0, last.1);
                        cr.line_to(canvas_x, canvas_y);
                        cr.stroke().unwrap();
                    }
                    Tool::Line => {
                        // Preview line - will be drawn on drag end
                    }
                    Tool::Rectangle | Tool::Ellipse => {
                        // Preview shape - will be drawn on drag end
                    }
                    _ => {}
                }
            }
        }
        *self.last_point.borrow_mut() = Some((canvas_x, canvas_y));
        if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
            drawing_area.queue_draw();
        }
    }

    fn handle_drag_end(&self, x: f64, y: f64) {
        let zoom = *self.zoom.borrow();
        let canvas_x = x / zoom;
        let canvas_y = y / zoom;

        if let Some(surface) = self.surface.borrow().as_ref() {
            let cr = Context::new(surface).unwrap();
            let tool = *self.tool.borrow();
            let color = *self.foreground_color.borrow();
            let brush_size = *self.brush_size.borrow();

            if let Some(last) = *self.last_point.borrow() {
                match tool {
                    Tool::Line => {
                        cr.set_source_rgba(color[0], color[1], color[2], color[3]);
                        cr.set_line_width(brush_size);
                        cr.set_line_cap(cairo::LineCap::Round);
                        cr.move_to(last.0, last.1);
                        cr.line_to(canvas_x, canvas_y);
                        cr.stroke().unwrap();
                    }
                    Tool::Rectangle => {
                        cr.set_source_rgba(color[0], color[1], color[2], color[3]);
                        cr.set_line_width(brush_size);
                        let x1 = last.0.min(canvas_x);
                        let y1 = last.1.min(canvas_y);
                        let w = (last.0 - canvas_x).abs();
                        let h = (last.1 - canvas_y).abs();
                        cr.rectangle(x1, y1, w, h);
                        cr.stroke().unwrap();
                    }
                    Tool::Ellipse => {
                        cr.set_source_rgba(color[0], color[1], color[2], color[3]);
                        cr.set_line_width(brush_size);
                        let cx = (last.0 + canvas_x) / 2.0;
                        let cy = (last.1 + canvas_y) / 2.0;
                        let rx = (last.0 - canvas_x).abs() / 2.0;
                        let ry = (last.1 - canvas_y).abs() / 2.0;
                        cr.translate(cx, cy);
                        cr.scale(rx, ry);
                        cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * std::f64::consts::PI);
                        cr.stroke().unwrap();
                    }
                    _ => {}
                }
            }
        }
        self.is_modified.replace(true);
        if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
            drawing_area.queue_draw();
        }
    }

    fn handle_scroll(&self, _dx: f64, dy: f64) {
        let mut zoom = *self.zoom.borrow();
        if dy > 0.0 {
            zoom = (zoom * 1.1).min(10.0);
        } else {
            zoom = (zoom / 1.1).max(0.1);
        }
        *self.zoom.borrow_mut() = zoom;
        if let Some(label) = self.zoom_label.borrow().as_ref() {
            label.set_text(&format!("{}%", (zoom * 100.0) as i32));
        }
        if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
            drawing_area.queue_draw();
        }
    }

    fn open_image(&self, path: &PathBuf) {
        if let Ok(mut file) = std::fs::File::open(path) {
            if let Ok(surface) = ImageSurface::create_from_png(&mut file) {
                // Resize canvas if needed
                let new_surface =
                    ImageSurface::create(Format::ARgb32, surface.width(), surface.height())
                        .unwrap();
                let cr = Context::new(&new_surface).unwrap();
                cr.set_source_surface(&surface, 0.0, 0.0).unwrap();
                cr.paint().unwrap();

                if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
                    drawing_area.set_content_width(surface.width());
                    drawing_area.set_content_height(surface.height());
                }

                self.surface.replace(Some(new_surface));
                self.file_path.replace(Some(path.clone()));
                self.is_modified.replace(false);
                self.undo_stack.borrow_mut().clear();
                self.redo_stack.borrow_mut().clear();
                self.push_undo();

                if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
                    drawing_area.queue_draw();
                }
            }
        }
    }

    fn save_image(&self, path: &PathBuf) {
        if let Some(surface) = self.surface.borrow().as_ref() {
            if let Ok(mut file) = std::fs::File::create(path) {
                if surface.write_to_png(&mut file).is_ok() {
                    *self.file_path.borrow_mut() = Some(path.clone());
                    *self.is_modified.borrow_mut() = false;
                }
            }
        }
    }

    fn new_canvas(&self) {
        let surface = ImageSurface::create(Format::ARgb32, 1920, 1080).unwrap();
        let cr = Context::new(&surface).unwrap();
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        cr.paint().unwrap();
        self.surface.replace(Some(surface));
        self.file_path.replace(None);
        self.is_modified.replace(false);
        self.undo_stack.borrow_mut().clear();
        self.redo_stack.borrow_mut().clear();
        self.push_undo();

        if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
            drawing_area.set_content_width(1920);
            drawing_area.set_content_height(1080);
            drawing_area.queue_draw();
        }
    }

    fn undo(&self) {
        if let Some(current) = self.surface.borrow().as_ref() {
            if let Some(previous) = self.undo_stack.borrow_mut().pop() {
                let current_copy =
                    ImageSurface::create(Format::ARgb32, current.width(), current.height())
                        .unwrap();
                let cr = Context::new(&current_copy).unwrap();
                cr.set_source_surface(current, 0.0, 0.0).unwrap();
                cr.paint().unwrap();
                self.redo_stack.borrow_mut().push(current_copy);

                self.surface.replace(Some(previous));
                if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
                    drawing_area.queue_draw();
                }
            }
        }
    }

    fn redo(&self) {
        if let Some(next) = self.redo_stack.borrow_mut().pop() {
            if let Some(current) = self.surface.borrow().as_ref() {
                let current_copy =
                    ImageSurface::create(Format::ARgb32, current.width(), current.height())
                        .unwrap();
                let cr = Context::new(&current_copy).unwrap();
                cr.set_source_surface(current, 0.0, 0.0).unwrap();
                cr.paint().unwrap();
                self.undo_stack.borrow_mut().push(current_copy);

                self.surface.replace(Some(next));
                if let Some(drawing_area) = self.drawing_area.borrow().as_ref() {
                    drawing_area.queue_draw();
                }
            }
        }
    }
}

pub struct PaintWindow {
    window: ApplicationWindow,
    inner: Rc<PaintWindowInner>,
}

impl PaintWindow {
    pub fn new(app: &Application) -> Self {
        let window = ApplicationWindow::new(app);
        window.set_default_size(1000, 700);
        window.set_title(Some("LEOS Paint"));

        // Apply Adwaita theme
        let settings = gtk4::Settings::default().unwrap();
        settings.set_gtk_theme_name(Some("Adwaita"));
        settings.set_gtk_application_prefer_dark_theme(true);

        let inner = Rc::new(PaintWindowInner::default());

        let this = Self { window, inner };

        this.setup_ui();
        this
    }

    fn setup_ui(&self) {
        // Create main layout
        let main_box = Box::new(Orientation::Vertical, 0);

        // Header bar
        let header = HeaderBar::new();
        header.set_show_title_buttons(true);
        header.set_title_widget(Some(&Label::new(Some("LEOS Paint"))));

        // Toolbar
        let toolbar = Box::new(Orientation::Horizontal, 6);
        toolbar.set_margin_start(12);
        toolbar.set_margin_end(12);
        toolbar.set_margin_top(6);
        toolbar.set_margin_bottom(6);

        // Tool buttons
        let tools = [
            ("Pencil", "edit-draw-symbolic", Tool::Pencil),
            ("Brush", "brush-symbolic", Tool::Brush),
            ("Eraser", "edit-erase-symbolic", Tool::Eraser),
            ("Line", "draw-line-symbolic", Tool::Line),
            ("Rectangle", "draw-rectangle-symbolic", Tool::Rectangle),
            ("Ellipse", "draw-ellipse-symbolic", Tool::Ellipse),
            ("Fill", "bucket-symbolic", Tool::Fill),
            ("Color Picker", "color-picker-symbolic", Tool::ColorPicker),
            ("Text", "format-text-symbolic", Tool::Text),
            ("Selection", "selection-symbolic", Tool::Selection),
        ];

        for (name, icon, tool) in tools {
            let btn = Button::from_icon_name(icon);
            btn.set_tooltip_text(Some(name));
            btn.add_css_class("flat");
            toolbar.append(&btn);

            let inner = self.inner.clone();
            btn.connect_clicked(move |_| {
                *inner.tool.borrow_mut() = tool;
                if let Some(label) = inner.tool_label.borrow().as_ref() {
                    label.set_text(name);
                }
            });
        }

        toolbar.append(&Separator::new(Orientation::Vertical));

        // Color pickers
        let fg_color_btn = ColorButton::new();
        fg_color_btn.set_title("Foreground Color");
        fg_color_btn.set_rgba(&gtk4::gdk::RGBA::new(0.0, 0.0, 0.0, 1.0));
        let inner = self.inner.clone();
        fg_color_btn.connect_rgba_notify(move |btn| {
            let rgba = btn.rgba();
            *inner.foreground_color.borrow_mut() = [
                rgba.red() as f64,
                rgba.green() as f64,
                rgba.blue() as f64,
                rgba.alpha() as f64,
            ];
        });
        toolbar.append(&fg_color_btn);

        let bg_color_btn = ColorButton::new();
        bg_color_btn.set_title("Background Color");
        bg_color_btn.set_rgba(&gtk4::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0));
        let inner = self.inner.clone();
        bg_color_btn.connect_rgba_notify(move |btn| {
            let rgba = btn.rgba();
            *inner.background_color.borrow_mut() = [
                rgba.red() as f64,
                rgba.green() as f64,
                rgba.blue() as f64,
                rgba.alpha() as f64,
            ];
        });
        toolbar.append(&bg_color_btn);

        toolbar.append(&Separator::new(Orientation::Vertical));

        // Brush size
        let brush_size_label = Label::new(Some("Brush:"));
        toolbar.append(&brush_size_label);

        let brush_size_scale = Scale::new(
            Orientation::Horizontal,
            Some(&Adjustment::new(5.0, 1.0, 50.0, 1.0, 5.0, 0.0)),
        );
        brush_size_scale.set_value(5.0);
        brush_size_scale.set_hexpand(true);
        brush_size_scale.set_draw_value(false);
        let inner = self.inner.clone();
        brush_size_scale.connect_value_changed(move |scale| {
            *inner.brush_size.borrow_mut() = scale.value();
        });
        toolbar.append(&brush_size_scale);

        toolbar.append(&Separator::new(Orientation::Vertical));

        // Undo/Redo
        let undo_btn = Button::from_icon_name("edit-undo-symbolic");
        undo_btn.set_tooltip_text(Some("Undo"));
        undo_btn.add_css_class("flat");
        toolbar.append(&undo_btn);

        let redo_btn = Button::from_icon_name("edit-redo-symbolic");
        redo_btn.set_tooltip_text(Some("Redo"));
        redo_btn.add_css_class("flat");
        toolbar.append(&redo_btn);

        header.pack_start(&toolbar);
        self.window.set_titlebar(Some(&header));

        // Main content area
        let content_box = Box::new(Orientation::Vertical, 0);

        // Drawing area with scrolled window
        let drawing_area = DrawingArea::new();
        drawing_area.set_content_width(1920);
        drawing_area.set_content_height(1080);
        let inner = self.inner.clone();
        drawing_area.set_draw_func(move |_, cr, width, height| {
            inner.draw_canvas(cr, width, height);
        });

        drawing_area.set_can_focus(true);
        drawing_area.set_focus_on_click(true);

        // Mouse events
        let gesture_click = GestureClick::new();
        let inner = self.inner.clone();
        gesture_click.connect_pressed(move |_, n_press, x, y| {
            inner.handle_press(n_press, x, y);
        });
        drawing_area.add_controller(gesture_click);

        let gesture_drag = GestureDrag::new();
        let inner = self.inner.clone();
        gesture_drag.connect_drag_begin(move |_, x, y| {
            inner.handle_drag_begin(x, y);
        });
        let inner = self.inner.clone();
        gesture_drag.connect_drag_update(move |_, x, y| {
            inner.handle_drag_update(x, y);
        });
        let inner = self.inner.clone();
        gesture_drag.connect_drag_end(move |_, x, y| {
            inner.handle_drag_end(x, y);
        });
        drawing_area.add_controller(gesture_drag);

        let scroll_controller = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        let inner = self.inner.clone();
        scroll_controller.connect_scroll(move |_, dx, dy| {
            inner.handle_scroll(dx, dy);
            glib::Propagation::Stop
        });
        drawing_area.add_controller(scroll_controller);

        self.inner.drawing_area.replace(Some(drawing_area.clone()));

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&drawing_area));
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        self.inner.scrolled_window.replace(Some(scrolled.clone()));

        content_box.append(&scrolled);

        // Status bar
        let status_bar = Box::new(Orientation::Horizontal, 12);
        status_bar.add_css_class("statusbar");
        status_bar.set_margin_start(12);
        status_bar.set_margin_end(12);
        status_bar.set_margin_top(4);
        status_bar.set_margin_bottom(4);

        let tool_label = Label::new(Some("Tool: Pencil"));
        self.inner.tool_label.replace(Some(tool_label.clone()));
        status_bar.append(&tool_label);

        let status_label = Label::new(Some("Ready"));
        status_label.set_hexpand(true);
        status_label.set_xalign(0.0);
        self.inner.status_label.replace(Some(status_label.clone()));
        status_bar.append(&status_label);

        let zoom_label = Label::new(Some("100%"));
        self.inner.zoom_label.replace(Some(zoom_label.clone()));
        status_bar.append(&zoom_label);

        content_box.append(&status_bar);

        main_box.append(&content_box);
        self.window.set_child(Some(&main_box));

        // Initialize canvas
        self.inner.init_canvas();
    }

    pub fn open_image(&self, path: &PathBuf) {
        self.inner.open_image(path);
    }

    pub fn undo(&self) {
        self.inner.undo();
    }

    pub fn redo(&self) {
        self.inner.redo();
    }

    pub fn new_canvas(&self) {
        self.inner.new_canvas();
    }

    pub fn save_image(&self) {
        if let Some(path) = self.inner.file_path.borrow().clone() {
            self.inner.save_image(&path);
        }
    }

    pub fn save_as_dialog(&self) {
        let dialog = FileDialog::new();
        dialog.set_title("Save As");

        let window = self.window.upcast_ref::<gtk4::Window>();
        let this = self.clone();
        dialog.save(Some(window), None::<&gio::Cancellable>, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    this.save_as_to_path(&path);
                }
            }
        });
    }

    fn save_as_to_path(&self, path: &PathBuf) {
        self.inner.save_image(path);
    }

    pub fn open_file_dialog(&self) {
        let dialog = FileDialog::new();
        dialog.set_title("Open File");

        let window = self.window.upcast_ref::<gtk4::Window>();
        let this = self.clone();
        dialog.open(Some(window), None::<&gio::Cancellable>, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    this.open_image(&path);
                }
            }
        });
    }

    pub fn present(&self) {
        self.window.present();
    }
}

impl Clone for PaintWindow {
    fn clone(&self) -> Self {
        Self {
            window: self.window.clone(),
            inner: self.inner.clone(),
        }
    }
}
