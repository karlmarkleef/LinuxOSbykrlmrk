//! Screenshot editor: Cairo rendering, annotation model, crop, resize, and
//! PNG/JPEG/WebP export.

use anyhow::{Context, Result};
use cairo::{Context as CairoContext, Format, ImageSurface};
use std::io::Cursor;

use crate::config::OutputFormat;

/// Annotation tools available in the editor toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Arrow,
    Rectangle,
    Ellipse,
    Text,
    Blur,
    Pen,
    Eraser,
}

impl Tool {
    /// Human-readable tool name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Arrow => "Arrow",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Text => "Text",
            Self::Blur => "Blur",
            Self::Pen => "Pen",
            Self::Eraser => "Eraser",
        }
    }
}

/// A single annotation. Coordinates are in image pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    Arrow {
        start: (f64, f64),
        end: (f64, f64),
        color: [f64; 4],
        stroke_width: f64,
    },
    Rectangle {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        color: [f64; 4],
        stroke_width: f64,
    },
    Ellipse {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        color: [f64; 4],
        stroke_width: f64,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        font_size: f64,
        color: [f64; 4],
    },
    Blur {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        block_size: f64,
    },
    Pen {
        points: Vec<(f64, f64)>,
        color: [f64; 4],
        stroke_width: f64,
    },
}

#[derive(Debug, Clone)]
enum Snapshot {
    Annotations(Vec<Annotation>),
    Full {
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        annotations: Vec<Annotation>,
    },
}

/// Editable screenshot document.
pub struct Editor {
    surface: ImageSurface,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    annotations: Vec<Annotation>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    tool: Tool,
    foreground: [f64; 4],
    stroke_width: f64,
    font_size: f64,
    pending: Option<Annotation>,
    pending_snapshot: Option<Snapshot>,
    drag_start: Option<(f64, f64)>,
    selection: Option<(f64, f64, f64, f64)>,
    dirty: bool,
}

impl Editor {
    /// Create an editor from encoded image bytes.
    pub fn new(image_data: &[u8]) -> Result<Self> {
        let image = image::load_from_memory(image_data).context("Failed to decode image")?;
        let rgba = image.to_rgba8();
        let (width, height) = rgba.dimensions();
        let raw = rgba.into_raw();
        let surface = surface_from_rgba(&raw, width, height)?;
        Ok(Self {
            surface,
            rgba: raw,
            width,
            height,
            annotations: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            tool: Tool::Select,
            foreground: [1.0, 0.0, 0.0, 1.0],
            stroke_width: 3.0,
            font_size: 20.0,
            pending: None,
            pending_snapshot: None,
            drag_start: None,
            selection: None,
            dirty: false,
        })
    }

    /// Image width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Image height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Current tool.
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Change the active tool.
    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        if tool != Tool::Select {
            self.selection = None;
        }
    }

    /// Set the annotation colour.
    pub fn set_foreground_color(&mut self, color: [f64; 4]) {
        self.foreground = color;
    }

    /// Set stroke width in image pixels.
    pub fn set_stroke_width(&mut self, width: f64) {
        self.stroke_width = width.clamp(1.0, 64.0);
    }

    /// Set the text annotation size in image pixels.
    pub fn set_font_size(&mut self, size: f64) {
        self.font_size = size.clamp(6.0, 256.0);
    }

    /// Current text size.
    pub fn font_size(&self) -> f64 {
        self.font_size
    }

    /// Whether the document has unsaved edits.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Mark the document as saved.
    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    /// Number of committed annotations.
    pub fn annotation_count(&self) -> usize {
        self.annotations.len()
    }

    /// Read-only annotation access, primarily for tests.
    #[cfg(test)]
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    /// Current crop selection in image pixels.
    pub fn selection(&self) -> Option<(u32, u32, u32, u32)> {
        self.selection.map(|selection| {
            let (x, y, width, height) = normalized_selection(selection);
            (
                x.max(0.0).round() as u32,
                y.max(0.0).round() as u32,
                width.max(1.0).round() as u32,
                height.max(1.0).round() as u32,
            )
        })
    }

    /// Start a pointer interaction.
    pub fn begin(&mut self, x: f64, y: f64) {
        match self.tool {
            Tool::Select => {
                self.drag_start = Some((x, y));
                self.selection = Some((x, y, 0.0, 0.0));
            }
            Tool::Arrow => {
                self.start_pending(Annotation::Arrow {
                    start: (x, y),
                    end: (x, y),
                    color: self.foreground,
                    stroke_width: self.stroke_width,
                });
            }
            Tool::Rectangle => {
                self.start_pending(Annotation::Rectangle {
                    x,
                    y,
                    width: 0.0,
                    height: 0.0,
                    color: self.foreground,
                    stroke_width: self.stroke_width,
                });
            }
            Tool::Ellipse => {
                self.start_pending(Annotation::Ellipse {
                    x,
                    y,
                    width: 0.0,
                    height: 0.0,
                    color: self.foreground,
                    stroke_width: self.stroke_width,
                });
            }
            Tool::Blur => {
                self.start_pending(Annotation::Blur {
                    x,
                    y,
                    width: 0.0,
                    height: 0.0,
                    block_size: 14.0,
                });
            }
            Tool::Pen => {
                self.start_pending(Annotation::Pen {
                    points: vec![(x, y)],
                    color: self.foreground,
                    stroke_width: self.stroke_width,
                });
            }
            Tool::Text | Tool::Eraser => {}
        }
    }

    fn start_pending(&mut self, annotation: Annotation) {
        self.pending_snapshot = Some(Snapshot::Annotations(self.annotations.clone()));
        self.drag_start = Some(match &annotation {
            Annotation::Arrow { start, .. } => *start,
            Annotation::Rectangle { x, y, .. }
            | Annotation::Ellipse { x, y, .. }
            | Annotation::Blur { x, y, .. } => (*x, *y),
            Annotation::Pen { points, .. } => points.first().copied().unwrap_or((0.0, 0.0)),
            Annotation::Text { x, y, .. } => (*x, *y),
        });
        self.pending = Some(annotation);
    }

    /// Update a pointer drag.
    pub fn drag(&mut self, x: f64, y: f64) {
        if self.tool == Tool::Select {
            if let Some((start_x, start_y)) = self.drag_start {
                self.selection = Some((
                    start_x.min(x),
                    start_y.min(y),
                    (x - start_x).abs(),
                    (y - start_y).abs(),
                ));
            }
            return;
        }

        let Some(start) = self.drag_start else {
            return;
        };
        let Some(annotation) = self.pending.as_mut() else {
            return;
        };
        match annotation {
            Annotation::Arrow { end, .. } => *end = (x, y),
            Annotation::Rectangle {
                x: left,
                y: top,
                width,
                height,
                ..
            }
            | Annotation::Ellipse {
                x: left,
                y: top,
                width,
                height,
                ..
            }
            | Annotation::Blur {
                x: left,
                y: top,
                width,
                height,
                ..
            } => {
                *left = start.0.min(x);
                *top = start.1.min(y);
                *width = (x - start.0).abs();
                *height = (y - start.1).abs();
            }
            Annotation::Pen { points, .. } => {
                if points
                    .last()
                    .map(|(last_x, last_y)| (x - last_x).hypot(y - last_y) >= 1.0)
                    .unwrap_or(true)
                {
                    points.push((x, y));
                }
            }
            Annotation::Text { .. } => {}
        }
    }

    /// Finish a pointer interaction and commit the annotation.
    pub fn end(&mut self, x: f64, y: f64) {
        if self.tool == Tool::Select {
            self.drag(x, y);
            if let Some(selection) = self.selection {
                let (_, _, width, height) = normalized_selection(selection);
                if width < 2.0 || height < 2.0 {
                    self.selection = None;
                }
            }
            self.drag_start = None;
            return;
        }

        self.drag(x, y);
        self.drag_start = None;

        let Some(annotation) = self.pending.take() else {
            self.pending_snapshot = None;
            return;
        };
        if !annotation_is_visible(&annotation) {
            self.pending_snapshot = None;
            return;
        }
        if let Some(snapshot) = self.pending_snapshot.take() {
            self.push_undo_snapshot(snapshot);
        }
        self.annotations.push(annotation);
        self.dirty = true;
    }

    /// Cancel an in-progress annotation.
    pub fn cancel_pending(&mut self) {
        self.pending = None;
        self.pending_snapshot = None;
        self.drag_start = None;
    }

    /// Add a text annotation at image coordinates.
    pub fn add_text(&mut self, x: f64, y: f64, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.push_undo();
        self.annotations.push(Annotation::Text {
            x,
            y,
            text: text.to_string(),
            font_size: self.font_size,
            color: self.foreground,
        });
        self.dirty = true;
        true
    }

    /// Remove the topmost annotation containing the point.
    pub fn erase_at(&mut self, x: f64, y: f64) -> bool {
        let index = self
            .annotations
            .iter()
            .rposition(|annotation| annotation_contains(annotation, x, y));
        let Some(index) = index else {
            return false;
        };
        self.push_undo();
        self.annotations.remove(index);
        self.dirty = true;
        true
    }

    /// Undo the last committed change.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        let current = match &snapshot {
            Snapshot::Annotations(_) => Snapshot::Annotations(self.annotations.clone()),
            Snapshot::Full { .. } => self.full_snapshot(),
        };
        if self.restore(snapshot) {
            self.redo.push(current);
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Redo the last undone change.
    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        let current = match &snapshot {
            Snapshot::Annotations(_) => Snapshot::Annotations(self.annotations.clone()),
            Snapshot::Full { .. } => self.full_snapshot(),
        };
        if self.restore(snapshot) {
            self.undo.push(current);
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Whether undo is available.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether redo is available.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn full_snapshot(&self) -> Snapshot {
        Snapshot::Full {
            rgba: self.rgba.clone(),
            width: self.width,
            height: self.height,
            annotations: self.annotations.clone(),
        }
    }

    fn push_undo(&mut self) {
        self.push_undo_snapshot(Snapshot::Annotations(self.annotations.clone()));
    }

    fn push_undo_full(&mut self) {
        self.push_undo_snapshot(self.full_snapshot());
    }

    fn push_undo_snapshot(&mut self, snapshot: Snapshot) {
        self.undo.push(snapshot);
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, snapshot: Snapshot) -> bool {
        match snapshot {
            Snapshot::Annotations(annotations) => {
                self.annotations = annotations;
            }
            Snapshot::Full {
                rgba,
                width,
                height,
                annotations,
            } => {
                let Ok(surface) = surface_from_rgba(&rgba, width, height) else {
                    return false;
                };
                self.surface = surface;
                self.rgba = rgba;
                self.width = width;
                self.height = height;
                self.annotations = annotations;
            }
        }
        self.pending = None;
        self.pending_snapshot = None;
        self.drag_start = None;
        self.selection = None;
        true
    }

    /// Crop to a rectangle in image pixels.
    pub fn crop(&mut self, x: u32, y: u32, width: u32, height: u32) -> bool {
        if width == 0 || height == 0 || x >= self.width || y >= self.height {
            return false;
        }
        let width = width.min(self.width - x);
        let height = height.min(self.height - y);
        if width == 0 || height == 0 {
            return false;
        }
        let Ok((rgba, image_width, image_height)) = self.flatten_rgba() else {
            return false;
        };
        let Some(image) = image::RgbaImage::from_raw(image_width, image_height, rgba) else {
            return false;
        };
        let cropped = image::imageops::crop_imm(&image, x, y, width, height).to_image();
        let raw = cropped.into_raw();
        let Ok(surface) = surface_from_rgba(&raw, width, height) else {
            return false;
        };

        self.push_undo_full();
        self.surface = surface;
        self.rgba = raw;
        self.width = width;
        self.height = height;
        self.annotations.clear();
        self.pending = None;
        self.pending_snapshot = None;
        self.drag_start = None;
        self.selection = None;
        self.dirty = true;
        true
    }

    /// Resize the flattened document.
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            return false;
        }
        if width == self.width && height == self.height {
            return false;
        }
        let Ok((rgba, image_width, image_height)) = self.flatten_rgba() else {
            return false;
        };
        let Some(image) = image::RgbaImage::from_raw(image_width, image_height, rgba) else {
            return false;
        };
        let resized =
            image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3);
        let raw = resized.into_raw();
        let Ok(surface) = surface_from_rgba(&raw, width, height) else {
            return false;
        };

        self.push_undo_full();
        self.surface = surface;
        self.rgba = raw;
        self.width = width;
        self.height = height;
        self.annotations.clear();
        self.pending = None;
        self.pending_snapshot = None;
        self.drag_start = None;
        self.selection = None;
        self.dirty = true;
        true
    }

    /// Render the document at the requested zoom.
    pub fn render(&self, context: &CairoContext, zoom: f64) {
        let zoom = zoom.clamp(0.05, 16.0);
        let _ = context.save();
        context.scale(zoom, zoom);
        let _ = context.set_source_surface(&self.surface, 0.0, 0.0);
        let _ = context.paint();
        for annotation in &self.annotations {
            self.draw_annotation(context, annotation);
        }
        if let Some(annotation) = &self.pending {
            self.draw_annotation(context, annotation);
        }
        if let Some(selection) = self.selection {
            self.draw_selection(context, selection);
        }
        let _ = context.restore();
    }

    fn draw_selection(&self, context: &CairoContext, selection: (f64, f64, f64, f64)) {
        let (x, y, width, height) = normalized_selection(selection);
        let _ = context.save();
        context.set_line_width(1.5);
        context.set_dash(&[6.0, 4.0], 0.0);
        context.set_source_rgba(0.0, 0.0, 0.0, 0.9);
        context.rectangle(x, y, width, height);
        let _ = context.stroke();
        context.set_dash(&[6.0, 4.0], 4.0);
        context.set_source_rgba(1.0, 1.0, 1.0, 0.9);
        context.rectangle(x, y, width, height);
        let _ = context.stroke();
        let _ = context.restore();
    }

    fn draw_annotation(&self, context: &CairoContext, annotation: &Annotation) {
        match annotation {
            Annotation::Arrow {
                start,
                end,
                color,
                stroke_width,
            } => {
                context.set_source_rgba(color[0], color[1], color[2], color[3]);
                context.set_line_width(*stroke_width);
                context.set_line_cap(cairo::LineCap::Round);
                context.move_to(start.0, start.1);
                context.line_to(end.0, end.1);
                let _ = context.stroke();

                let angle = (end.1 - start.1).atan2(end.0 - start.0);
                let head = (*stroke_width * 4.0).max(12.0);
                context.move_to(end.0, end.1);
                context.line_to(
                    end.0 - head * (angle + 0.5).cos(),
                    end.1 - head * (angle + 0.5).sin(),
                );
                context.line_to(
                    end.0 - head * (angle - 0.5).cos(),
                    end.1 - head * (angle - 0.5).sin(),
                );
                context.close_path();
                let _ = context.fill();
            }
            Annotation::Rectangle {
                x,
                y,
                width,
                height,
                color,
                stroke_width,
            } => {
                let (x, y, width, height) = normalized_rect(*x, *y, *width, *height);
                context.set_source_rgba(color[0], color[1], color[2], color[3]);
                context.set_line_width(*stroke_width);
                context.rectangle(x, y, width, height);
                let _ = context.stroke();
            }
            Annotation::Ellipse {
                x,
                y,
                width,
                height,
                color,
                stroke_width,
            } => {
                let (x, y, width, height) = normalized_rect(*x, *y, *width, *height);
                let radius_x = width / 2.0;
                let radius_y = height / 2.0;
                if radius_x <= 0.0 || radius_y <= 0.0 {
                    return;
                }
                let _ = context.save();
                context.translate(x + radius_x, y + radius_y);
                context.scale(radius_x, radius_y);
                context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                let _ = context.restore();
                context.set_source_rgba(color[0], color[1], color[2], color[3]);
                context.set_line_width(*stroke_width);
                let _ = context.stroke();
            }
            Annotation::Text {
                x,
                y,
                text,
                font_size,
                color,
            } => {
                context.set_source_rgba(color[0], color[1], color[2], color[3]);
                context.select_font_face(
                    "Sans",
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Normal,
                );
                context.set_font_size(*font_size);
                for (index, line) in text.lines().enumerate() {
                    let baseline = y + font_size * (1.0 + index as f64 * 1.25);
                    context.move_to(*x, baseline);
                    let _ = context.show_text(line);
                }
            }
            Annotation::Blur {
                x,
                y,
                width,
                height,
                block_size,
            } => {
                self.draw_blur(context, *x, *y, *width, *height, *block_size);
            }
            Annotation::Pen {
                points,
                color,
                stroke_width,
            } => {
                if points.len() < 2 {
                    return;
                }
                context.set_source_rgba(color[0], color[1], color[2], color[3]);
                context.set_line_width(*stroke_width);
                context.set_line_cap(cairo::LineCap::Round);
                context.set_line_join(cairo::LineJoin::Round);
                context.move_to(points[0].0, points[0].1);
                for point in &points[1..] {
                    context.line_to(point.0, point.1);
                }
                let _ = context.stroke();
            }
        }
    }

    fn draw_blur(
        &self,
        context: &CairoContext,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        block_size: f64,
    ) {
        let (x, y, width, height) = normalized_rect(x, y, width, height);
        let left = x.max(0.0).floor() as usize;
        let top = y.max(0.0).floor() as usize;
        let right = ((x + width).ceil() as usize).min(self.width as usize);
        let bottom = ((y + height).ceil() as usize).min(self.height as usize);
        if right <= left || bottom <= top {
            return;
        }
        let block = block_size.max(2.0).round() as usize;
        for block_y in (top..bottom).step_by(block) {
            for block_x in (left..right).step_by(block) {
                let block_right = (block_x + block).min(right);
                let block_bottom = (block_y + block).min(bottom);
                let mut red = 0u64;
                let mut green = 0u64;
                let mut blue = 0u64;
                let mut count = 0u64;
                for pixel_y in block_y..block_bottom {
                    for pixel_x in block_x..block_right {
                        let index = (pixel_y * self.width as usize + pixel_x) * 4;
                        if index + 3 < self.rgba.len() {
                            red += self.rgba[index] as u64;
                            green += self.rgba[index + 1] as u64;
                            blue += self.rgba[index + 2] as u64;
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    continue;
                }
                context.set_source_rgb(
                    red as f64 / count as f64 / 255.0,
                    green as f64 / count as f64 / 255.0,
                    blue as f64 / count as f64 / 255.0,
                );
                context.rectangle(
                    block_x as f64,
                    block_y as f64,
                    (block_right - block_x) as f64,
                    (block_bottom - block_y) as f64,
                );
                let _ = context.fill();
            }
        }
    }

    /// Flatten the document to PNG bytes.
    pub fn export_png(&self) -> Result<Vec<u8>> {
        let surface = self.flatten_surface()?;
        let mut output = Vec::new();
        surface
            .write_to_png(&mut Cursor::new(&mut output))
            .context("Failed to encode PNG")?;
        Ok(output)
    }

    /// Flatten the document to straight RGBA bytes.
    pub fn flatten_rgba(&self) -> Result<(Vec<u8>, u32, u32)> {
        let surface = self.flatten_surface()?;
        let stride = surface.stride() as usize;
        let width = self.width as usize;
        let height = self.height as usize;
        let mut rgba = vec![0u8; width * height * 4];
        surface
            .with_data(|data| {
                for row in 0..height {
                    for column in 0..width {
                        let source = row * stride + column * 4;
                        let target = (row * width + column) * 4;
                        let blue = data[source];
                        let green = data[source + 1];
                        let red = data[source + 2];
                        let alpha = data[source + 3];
                        if alpha == 0 {
                            rgba[target] = 0;
                            rgba[target + 1] = 0;
                            rgba[target + 2] = 0;
                            rgba[target + 3] = 0;
                        } else if alpha == 255 {
                            rgba[target] = red;
                            rgba[target + 1] = green;
                            rgba[target + 2] = blue;
                            rgba[target + 3] = 255;
                        } else {
                            let alpha = alpha as u32;
                            rgba[target] = ((red as u32 * 255) / alpha).min(255) as u8;
                            rgba[target + 1] = ((green as u32 * 255) / alpha).min(255) as u8;
                            rgba[target + 2] = ((blue as u32 * 255) / alpha).min(255) as u8;
                            rgba[target + 3] = alpha as u8;
                        }
                    }
                }
            })
            .context("Failed to read flattened image data")?;
        Ok((rgba, self.width, self.height))
    }

    fn flatten_surface(&self) -> Result<ImageSurface> {
        let surface = ImageSurface::create(Format::ARgb32, self.width as i32, self.height as i32)
            .context("Failed to create export surface")?;
        let context = CairoContext::new(&surface).context("Failed to create Cairo context")?;
        context
            .set_source_surface(&self.surface, 0.0, 0.0)
            .context("Failed to set source surface")?;
        context.paint().context("Failed to paint base image")?;
        for annotation in &self.annotations {
            self.draw_annotation(&context, annotation);
        }
        if let Some(annotation) = &self.pending {
            self.draw_annotation(&context, annotation);
        }
        Ok(surface)
    }

    /// Export in the requested format.
    pub fn export(&self, format: OutputFormat, quality: u8) -> Result<Vec<u8>> {
        match format {
            OutputFormat::Png => self.export_png(),
            OutputFormat::Jpeg => {
                let (rgba, width, height) = self.flatten_rgba()?;
                let image = image::RgbaImage::from_raw(width, height, rgba)
                    .context("Failed to build RGBA image")?;
                let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
                let mut output = Vec::new();
                let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
                    &mut output,
                    quality.clamp(1, 100),
                );
                encoder
                    .encode_image(&image::DynamicImage::ImageRgb8(rgb))
                    .context("Failed to encode JPEG")?;
                Ok(output)
            }
            OutputFormat::Webp => {
                let (rgba, width, height) = self.flatten_rgba()?;
                let mut output = Vec::new();
                image::codecs::webp::WebPEncoder::new_lossless(&mut output)
                    .encode(&rgba, width, height, image::ColorType::Rgba8)
                    .context("Failed to encode WebP")?;
                Ok(output)
            }
        }
    }
}

fn surface_from_rgba(rgba: &[u8], width: u32, height: u32) -> Result<ImageSurface> {
    let stride = width
        .checked_mul(4)
        .context("Image width overflows the surface stride")?;
    let mut premultiplied = rgba.to_vec();
    for pixel in premultiplied.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha != 255 {
            pixel[0] = ((pixel[0] as u32 * alpha) / 255) as u8;
            pixel[1] = ((pixel[1] as u32 * alpha) / 255) as u8;
            pixel[2] = ((pixel[2] as u32 * alpha) / 255) as u8;
        }
        pixel.swap(0, 2);
    }
    ImageSurface::create_for_data(
        premultiplied,
        Format::ARgb32,
        width as i32,
        height as i32,
        stride as i32,
    )
    .context("Failed to create Cairo image surface")
}

fn normalized_rect(x: f64, y: f64, width: f64, height: f64) -> (f64, f64, f64, f64) {
    (
        x.min(x + width),
        y.min(y + height),
        width.abs(),
        height.abs(),
    )
}

fn normalized_selection(selection: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    normalized_rect(selection.0, selection.1, selection.2, selection.3)
}

fn annotation_is_visible(annotation: &Annotation) -> bool {
    match annotation {
        Annotation::Arrow { start, end, .. } => {
            (end.0 - start.0).abs() >= 1.0 || (end.1 - start.1).abs() >= 1.0
        }
        Annotation::Rectangle { width, height, .. }
        | Annotation::Ellipse { width, height, .. }
        | Annotation::Blur { width, height, .. } => width.abs() >= 1.0 && height.abs() >= 1.0,
        Annotation::Text { text, .. } => !text.trim().is_empty(),
        Annotation::Pen { points, .. } => points.len() >= 2,
    }
}

fn annotation_bounds(annotation: &Annotation) -> Option<(f64, f64, f64, f64)> {
    match annotation {
        Annotation::Arrow {
            start,
            end,
            stroke_width,
            ..
        } => {
            let padding = stroke_width * 3.0;
            Some((
                start.0.min(end.0) - padding,
                start.1.min(end.1) - padding,
                (end.0 - start.0).abs() + padding * 2.0,
                (end.1 - start.1).abs() + padding * 2.0,
            ))
        }
        Annotation::Rectangle {
            x,
            y,
            width,
            height,
            stroke_width,
            ..
        }
        | Annotation::Ellipse {
            x,
            y,
            width,
            height,
            stroke_width,
            ..
        } => {
            let (x, y, width, height) = normalized_rect(*x, *y, *width, *height);
            let padding = stroke_width * 2.0;
            Some((
                x - padding,
                y - padding,
                width + padding * 2.0,
                height + padding * 2.0,
            ))
        }
        Annotation::Blur {
            x,
            y,
            width,
            height,
            ..
        } => {
            let (x, y, width, height) = normalized_rect(*x, *y, *width, *height);
            Some((x, y, width, height))
        }
        Annotation::Text {
            x,
            y,
            text,
            font_size,
            ..
        } => {
            let lines = text.lines().count().max(1) as f64;
            let longest = text
                .lines()
                .map(|line| line.chars().count())
                .max()
                .unwrap_or(1) as f64;
            Some((*x, *y, longest * font_size * 0.6, lines * font_size * 1.25))
        }
        Annotation::Pen {
            points,
            stroke_width,
            ..
        } => {
            let first = points.first()?;
            let mut min_x = first.0;
            let mut min_y = first.1;
            let mut max_x = first.0;
            let mut max_y = first.1;
            for (x, y) in points {
                min_x = min_x.min(*x);
                min_y = min_y.min(*y);
                max_x = max_x.max(*x);
                max_y = max_y.max(*y);
            }
            let padding = stroke_width * 2.0;
            Some((
                min_x - padding,
                min_y - padding,
                max_x - min_x + padding * 2.0,
                max_y - min_y + padding * 2.0,
            ))
        }
    }
}

fn annotation_contains(annotation: &Annotation, x: f64, y: f64) -> bool {
    annotation_bounds(annotation)
        .map(|(left, top, width, height)| {
            x >= left && x <= left + width && y >= top && y <= top + height
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba(color));
        let mut output = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut output), image::ImageFormat::Png)
            .expect("encode png");
        output
    }

    fn editor() -> Editor {
        Editor::new(&solid_png(40, 30, [20, 40, 60, 255])).expect("editor")
    }

    #[test]
    fn creates_editor_from_png() {
        let editor = editor();
        assert_eq!(editor.width(), 40);
        assert_eq!(editor.height(), 30);
        assert!(!editor.is_dirty());
        assert!(!editor.can_undo());
    }

    #[test]
    fn draws_rectangle_and_undoes() {
        let mut editor = editor();
        editor.set_tool(Tool::Rectangle);
        editor.begin(5.0, 5.0);
        editor.drag(20.0, 15.0);
        editor.end(20.0, 15.0);
        assert_eq!(editor.annotation_count(), 1);
        assert!(editor.can_undo());
        assert!(editor.is_dirty());

        assert!(editor.undo());
        assert_eq!(editor.annotation_count(), 0);
        assert!(editor.can_redo());

        assert!(editor.redo());
        assert_eq!(editor.annotation_count(), 1);
    }

    #[test]
    fn zero_sized_drag_is_not_committed() {
        let mut editor = editor();
        editor.set_tool(Tool::Ellipse);
        editor.begin(5.0, 5.0);
        editor.end(5.0, 5.0);
        assert_eq!(editor.annotation_count(), 0);
        assert!(!editor.can_undo());
    }

    #[test]
    fn selection_normalizes_reverse_drag() {
        let mut editor = editor();
        editor.set_tool(Tool::Select);
        editor.begin(25.0, 20.0);
        editor.end(5.0, 4.0);
        assert_eq!(editor.selection(), Some((5, 4, 20, 16)));
    }

    #[test]
    fn adds_and_erases_text() {
        let mut editor = editor();
        assert!(editor.add_text(2.0, 2.0, "hello"));
        assert_eq!(editor.annotation_count(), 1);
        assert!(editor.erase_at(3.0, 3.0));
        assert_eq!(editor.annotation_count(), 0);
    }

    #[test]
    fn crop_and_undo_restore_size() {
        let mut editor = editor();
        assert!(editor.crop(10, 5, 20, 15));
        assert_eq!(editor.width(), 20);
        assert_eq!(editor.height(), 15);
        assert!(editor.undo());
        assert_eq!(editor.width(), 40);
        assert_eq!(editor.height(), 30);
    }

    #[test]
    fn resize_and_undo_restore_size() {
        let mut editor = editor();
        assert!(editor.resize(80, 60));
        assert_eq!(editor.width(), 80);
        assert_eq!(editor.height(), 60);
        assert!(editor.undo());
        assert_eq!(editor.width(), 40);
        assert_eq!(editor.height(), 30);
    }

    #[test]
    fn exports_all_formats() {
        let mut editor = editor();
        editor.set_tool(Tool::Rectangle);
        editor.begin(2.0, 2.0);
        editor.end(20.0, 15.0);

        let png = editor.export(OutputFormat::Png, 100).expect("png");
        let png_image = image::load_from_memory(&png).expect("decode png");
        assert_eq!((png_image.width(), png_image.height()), (40, 30));

        let jpeg = editor.export(OutputFormat::Jpeg, 85).expect("jpeg");
        let jpeg_image = image::load_from_memory(&jpeg).expect("decode jpeg");
        assert_eq!((jpeg_image.width(), jpeg_image.height()), (40, 30));

        let webp = editor.export(OutputFormat::Webp, 85).expect("webp");
        let webp_image = image::load_from_memory(&webp).expect("decode webp");
        assert_eq!((webp_image.width(), webp_image.height()), (40, 30));
    }

    #[test]
    fn blur_annotation_exports_without_panicking() {
        let mut editor = editor();
        editor.set_tool(Tool::Blur);
        editor.begin(4.0, 4.0);
        editor.end(24.0, 20.0);
        assert_eq!(editor.annotation_count(), 1);
        let png = editor.export(OutputFormat::Png, 100).expect("png");
        assert!(!png.is_empty());
    }

    #[test]
    fn pen_records_multiple_points() {
        let mut editor = editor();
        editor.set_tool(Tool::Pen);
        editor.begin(1.0, 1.0);
        editor.drag(10.0, 10.0);
        editor.drag(20.0, 5.0);
        editor.end(25.0, 15.0);
        assert_eq!(editor.annotation_count(), 1);
        match &editor.annotations()[0] {
            Annotation::Pen { points, .. } => assert!(points.len() >= 3),
            other => panic!("unexpected annotation: {other:?}"),
        }
    }
}
