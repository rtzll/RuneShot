//! Edits use original pixel coordinates, even after cropping or resizing the window.
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ImageDecoder, ImageEncoder, ImageReader, RgbaImage};
use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, TransformOptions};
use rune::{Color, LineCap, Pixels, Shape};
use tiny_skia as sk;

pub type Point = [f32; 2];
pub const COLORS: [(&str, u32); 6] = [
    ("Coral", 0xff514b),
    ("Yellow", 0xffcf38),
    ("Mint", 0x29da96),
    ("Blue", 0x409aff),
    ("Violet", 0xad7cff),
    ("White", 0xffffff),
];

pub fn color(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    let linear = |v| rune::color::srgb_decode(v as f32 / 255.);
    Color {
        r: linear(r),
        g: linear(g),
        b: linear(b),
        a: 1.,
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tool {
    #[default]
    Arrow,
    Number,
    Text,
    Box,
    Oval,
    Pen,
    Highlight,
    Spotlight,
    Pixelate,
    Redact,
    Crop,
}

impl Tool {
    pub const ALL: [Self; 11] = [
        Self::Arrow,
        Self::Number,
        Self::Text,
        Self::Box,
        Self::Oval,
        Self::Pen,
        Self::Highlight,
        Self::Spotlight,
        Self::Pixelate,
        Self::Redact,
        Self::Crop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Arrow => "Arrow",
            Self::Number => "Number",
            Self::Text => "Text",
            Self::Box => "Box",
            Self::Oval => "Oval",
            Self::Pen => "Pen",
            Self::Highlight => "Highlight",
            Self::Spotlight => "Spotlight",
            Self::Pixelate => "Pixelate",
            Self::Redact => "Redact",
            Self::Crop => "Crop",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Text => "Click to type · Return to finish · Double-click to edit",
            Self::Number => "Click to add a numbered step",
            Self::Arrow => "Drag to point at a detail",
            Self::Box => "Drag to outline a rectangle",
            Self::Oval => "Drag to circle a detail",
            Self::Pen => "Drag to draw freehand",
            Self::Highlight => "Drag to highlight a region",
            Self::Spotlight => "Dim everything outside the selected areas",
            Self::Pixelate => "Obscure details · Use Redact for sensitive text",
            Self::Redact => "Drag to cover pixels with solid black",
            Self::Crop => "Drag to crop · Esc to cancel",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Pixelate => "X",
            _ => &self.name()[..1],
        }
    }

    pub fn region(self) -> bool {
        matches!(
            self,
            Self::Highlight
                | Self::Arrow
                | Self::Text
                | Self::Number
                | Self::Spotlight
                | Self::Pixelate
                | Self::Redact
                | Self::Box
                | Self::Oval
        )
    }

    pub fn uses_color(self) -> bool {
        matches!(
            self,
            Self::Text
                | Self::Number
                | Self::Arrow
                | Self::Box
                | Self::Oval
                | Self::Pen
                | Self::Highlight
        )
    }
    pub fn uses_width(self) -> bool {
        self.uses_color() && self != Self::Highlight
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Frame {
    pub fn between(a: Point, b: Point) -> Self {
        let x = a[0].min(b[0]).floor() as u32;
        let y = a[1].min(b[1]).floor() as u32;
        Self {
            x,
            y,
            w: a[0].max(b[0]).ceil() as u32 - x,
            h: a[1].max(b[1]).ceil() as u32 - y,
        }
    }

    pub fn at(self, x: f32, y: f32, w: f32, h: f32) -> Point {
        [
            self.x as f32 + (x / w).clamp(0., 1.) * self.w as f32,
            self.y as f32 + (y / h).clamp(0., 1.) * self.h as f32,
        ]
    }

    pub fn map(self, p: Point, scale: f32) -> Point {
        [
            (p[0] - self.x as f32) * scale,
            (p[1] - self.y as f32) * scale,
        ]
    }
}

#[derive(Clone)]
pub struct Mark {
    pub tool: Tool,
    pub rgb: u32,
    pub width: f32,
    pub label: Option<crate::label::Label>,
    pub points: Vec<Point>,
}

impl Mark {
    pub fn start(tool: Tool, rgb: u32, width: f32, point: Point) -> Self {
        Self {
            tool,
            rgb,
            width,
            label: None,
            points: vec![point, point],
        }
    }
    pub fn extend(&mut self, p: Point) {
        if self.label.is_some() {
            return;
        }
        if self.tool == Tool::Pen && self.points[0] != self.points[1] {
            if self.points.last() != Some(&p) {
                self.points.push(p);
            }
        } else {
            self.points[1] = p;
        }
    }
    pub fn bounds(&self) -> Frame {
        if let Some(l) = &self.label {
            let (w, h) = l.size();
            let [x, y] = self.points[0];
            return Frame {
                x: x as u32,
                y: y as u32,
                w,
                h,
            };
        }
        Frame::between(self.points[0], self.points[1])
    }

    pub fn valid(&self) -> bool {
        let [ax, ay] = self.points[0];
        let [bx, by] = self.points[1];
        match self.tool {
            Tool::Text | Tool::Number => self.label.is_some(),
            Tool::Pen => true,
            Tool::Arrow => (bx - ax).hypot(by - ay) >= 1.,
            _ => (ax - bx).abs() >= 1. && (ay - by).abs() >= 1.,
        }
    }

    // One geometry description drives both the live Rune canvas and the PNG rasterizer.
    fn paths(&self, mut draw: impl FnMut(Vec<Point>, bool, bool)) {
        let a = self.points[0];
        let b = self.points[1];
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        match self.tool {
            Tool::Arrow => {
                let len = dx.hypot(dy);
                if len == 0. {
                    return;
                }
                let (ux, uy) = (dx / len, dy / len);
                let h = (self.width * 4.8).min(len * 0.65);
                let head = |back: f32, side: f32| {
                    [
                        b[0] - h * (back * ux + side * uy),
                        b[1] - h * (back * uy - side * ux),
                    ]
                };
                draw(vec![a, head(0.65, 0.)], false, false);
                draw(
                    vec![b, head(1., 0.46), head(0.75, 0.), head(1., -0.46)],
                    true,
                    true,
                );
            }
            Tool::Box => draw(vec![a, [b[0], a[1]], b, [a[0], b[1]]], true, false),
            Tool::Oval => draw(
                (0..96)
                    .map(|i| {
                        let (s, c) = (i as f32 * std::f32::consts::TAU / 96.).sin_cos();
                        [a[0] + dx * (1. + c) * 0.5, a[1] + dy * (1. + s) * 0.5]
                    })
                    .collect(),
                true,
                false,
            ),
            Tool::Pen => draw(self.points.clone(), false, false),
            Tool::Highlight | Tool::Redact => {
                let Frame { x, y, w, h } = self.bounds();
                let (l, r, t, b) = (x as f32, (x + w) as f32, y as f32, (y + h) as f32);
                draw(vec![[l, t], [r, t], [r, b], [l, b]], true, true);
            }
            Tool::Text | Tool::Number | Tool::Crop | Tool::Pixelate | Tool::Spotlight => {}
        }
    }

    fn ink(&self) -> (u32, u8) {
        match self.tool {
            Tool::Redact => (0, 255),
            Tool::Highlight => (self.rgb, 100),
            _ => (self.rgb, 255),
        }
    }

    pub fn preview(&self, mut shape: Shape, frame: Frame, scale: f32) -> Shape {
        let (rgb, alpha) = self.ink();
        let ink = color(rgb).alpha(alpha as f32 / 255.);
        self.paths(|path, closed, fill| {
            let p: Vec<Point> = path.into_iter().map(|pt| frame.map(pt, scale)).collect();
            let base = std::mem::take(&mut shape);
            shape = if fill {
                base.fill(p, ink)
            } else {
                base.stroke_with(p, closed, self.width * scale, LineCap::Round, ink)
            };
        });
        shape
    }

    fn rasterize(&self, layer: &mut sk::Pixmap, frame: Frame) {
        if let Some(label) = &self.label {
            label.draw(
                layer,
                self.points[0][0] as i32 - frame.x as i32,
                self.points[0][1] as i32 - frame.y as i32,
            );
            return;
        }
        let (rgb, a) = self.ink();
        let [_, r, g, b] = rgb.to_be_bytes();
        let mut paint = sk::Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        paint.anti_alias = self.tool != Tool::Redact;
        let stroke = sk::Stroke {
            width: self.width,
            line_cap: sk::LineCap::Round,
            line_join: sk::LineJoin::Round,
            ..Default::default()
        };
        let shift = sk::Transform::from_translate(-(frame.x as f32), -(frame.y as f32));
        self.paths(|pts, closed, fill| {
            let mut pb = sk::PathBuilder::new();
            pb.move_to(pts[0][0], pts[0][1]);
            for &[x, y] in &pts[1..] {
                pb.line_to(x, y);
            }
            if closed {
                pb.close();
            }
            if let Some(path) = pb.finish() {
                if fill {
                    layer.fill_path(&path, &paint, sk::FillRule::Winding, shift, None);
                } else {
                    layer.stroke_path(&path, &paint, &stroke, shift, None);
                }
            }
        });
    }
}

// A drag on an older mark must preserve its position in the layer stack. Record
// one inverse operation at release, never intermediate frames or image buffers.
#[derive(Clone)]
enum Change {
    Batch(Vec<Change>),
    Insert(usize, Mark),
    Remove(usize),
    Replace(usize, Mark),
}

impl Change {
    fn apply(self, marks: &mut Vec<Mark>) -> Self {
        match self {
            Self::Batch(steps) => {
                let mut inverse: Vec<_> = steps.into_iter().map(|step| step.apply(marks)).collect();
                inverse.reverse();
                Self::Batch(inverse)
            }
            Self::Insert(i, m) => {
                marks.insert(i, m);
                Self::Remove(i)
            }
            Self::Remove(i) => Self::Insert(i, marks.remove(i)),
            Self::Replace(i, m) => Self::Replace(i, std::mem::replace(&mut marks[i], m)),
        }
    }
}

#[derive(Clone)]
pub struct Document {
    pub source: Pixels,
    pub label: &'static str,
    pub edits: Vec<Mark>,
    undo: Vec<Change>,
    redo: Vec<Change>,
}

impl Document {
    /// Share the immutable source and copy just the visible edits for a worker.
    pub fn snapshot(&self) -> Self {
        Self {
            source: self.source.clone(),
            label: self.label,
            edits: self.edits.clone(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn decode(bytes: &[u8], label: &'static str) -> Result<Self, String> {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        reader.limits(limits);
        let mut decoder = reader
            .into_decoder()
            .map_err(|_| "Open a PNG or JPEG up to 8192 pixels per side.".to_string())?;
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let profile = decoder.icc_profile().ok().flatten();
        let mut img = image::DynamicImage::from_decoder(decoder)
            .map_err(|_| "Could not decode this image.".to_string())?;
        img.apply_orientation(orientation);
        let mut img = img.into_rgba8();
        // Screenshots on wide-gamut Macs can carry a display profile. Rune pixels and our
        // exported PNGs share one sRGB working space.
        if let Some(icc) = profile
            && icc.len() <= 16 * 1024 * 1024
            && let Ok(src) = ColorProfile::new_from_slice(&icc)
            && src.color_space == DataColorSpace::Rgb
            && let Ok(convert) = src.create_transform_8bit(
                Layout::Rgba,
                &ColorProfile::new_srgb(),
                Layout::Rgba,
                TransformOptions {
                    rendering_intent: RenderingIntent::RelativeColorimetric,
                    ..Default::default()
                },
            )
        {
            let mut row = vec![0; img.width() as usize * 4];
            for strip in img.chunks_exact_mut(row.len()) {
                convert
                    .transform(strip, &mut row)
                    .map_err(|e| e.to_string())?;
                strip.copy_from_slice(&row);
            }
        }
        Ok(Self::from_image(img, label))
    }

    pub fn from_image(img: RgbaImage, label: &'static str) -> Self {
        let source = Pixels::new();
        source.set(img.width(), img.height(), img.into_raw());
        Self {
            source,
            label,
            edits: vec![],
            undo: vec![],
            redo: vec![],
        }
    }
    pub fn frame(&self) -> Frame {
        let (w, h) = self.source.size();
        self.edits
            .iter()
            .rev()
            .find(|m| m.tool == Tool::Crop)
            .map(Mark::bounds)
            .unwrap_or(Frame { x: 0, y: 0, w, h })
    }
    fn change(&mut self, change: Change) {
        self.undo.push(change.apply(&mut self.edits));
        crate::label::renumber(&mut self.edits);
        self.redo.clear();
    }
    pub fn commit_group(&mut self, marks: Vec<Mark>) {
        let steps: Vec<_> = marks
            .into_iter()
            .filter(Mark::valid)
            .enumerate()
            .map(|(i, m)| Change::Insert(self.edits.len() + i, m))
            .collect();
        if !steps.is_empty() {
            self.change(Change::Batch(steps))
        }
    }
    pub fn commit(&mut self, mark: Mark) {
        if mark.valid() {
            self.change(Change::Insert(self.edits.len(), mark));
        }
    }
    pub fn replace(&mut self, i: usize, mark: Mark) {
        if mark.valid()
            && (mark.points != self.edits[i].points
                || mark.tool == Tool::Text
                    && mark.label.as_ref().map(|l| (&l.text, l.backing))
                        != self.edits[i].label.as_ref().map(|l| (&l.text, l.backing)))
        {
            self.change(Change::Replace(i, mark));
        }
    }
    pub fn remove(&mut self, i: usize) {
        self.change(Change::Remove(i));
    }
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(change) = self.undo.pop() {
            self.redo.push(change.apply(&mut self.edits));
            crate::label::renumber(&mut self.edits);
        }
    }
    pub fn redo(&mut self) {
        if let Some(change) = self.redo.pop() {
            self.undo.push(change.apply(&mut self.edits));
            crate::label::renumber(&mut self.edits);
        }
    }

    pub fn render(&self) -> Result<RgbaImage, String> {
        let frame @ Frame { x, y, w, h } = self.frame();
        let mut out = self
            .source
            .with_rgba(|stride, _, rgba| {
                let mut cropped = RgbaImage::new(w, h);
                for (row, dst) in cropped.chunks_exact_mut(w as usize * 4).enumerate() {
                    let offset = ((y + row as u32) * stride + x) as usize * 4;
                    dst.copy_from_slice(&rgba[offset..offset + dst.len()]);
                }
                cropped
            })
            .ok_or("Image data is unavailable.")?;
        self.pixelate(&mut out, frame);
        if self
            .edits
            .iter()
            .any(|m| !matches!(m.tool, Tool::Crop | Tool::Spotlight | Tool::Pixelate))
        {
            let mut layer = sk::Pixmap::new(w, h).ok_or("Image is too large.")?;
            for edit in &self.edits {
                edit.rasterize(&mut layer, frame);
            }
            // Only blend marked pixels. In particular, keep untouched RGB and alpha bytes exact.
            for (dst, src) in out.pixels_mut().zip(layer.pixels()) {
                if src.alpha() != 0 {
                    use image::Pixel;
                    let p = src.demultiply();
                    dst.blend(&image::Rgba([p.red(), p.green(), p.blue(), p.alpha()]));
                }
            }
        }
        self.dim(&mut out, frame);
        Ok(out)
    }
    pub fn png(&self) -> Result<Vec<u8>, String> {
        Self::encode_png(&self.render()?)
    }

    pub fn preview_image(&self) -> Result<(Pixels, Vec<u8>), String> {
        // Both the card and the drag payload must use the exact same flattened pixels.
        let img = self.render()?;
        let png = Self::encode_png(&img)?;
        let pixels = Pixels::new();
        pixels.set(img.width(), img.height(), img.into_raw());
        Ok((pixels, png))
    }

    pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Adaptive)
            .write_image(
                img,
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    }
    pub fn filename() -> String {
        let ms = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let t = rune::LocalTime::at(ms as i64);
        format!(
            "RuneShot {:04}-{:02}-{:02} at {:02}.{:02}.{:02}.png",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        )
    }

    fn write_temp(&self, folder: &Path) -> Result<tempfile::NamedTempFile, String> {
        let bytes = self.png()?;
        let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
        temp.write_all(&bytes).map_err(|e| e.to_string())?;
        Ok(temp)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let temp = self.write_temp(path.parent().unwrap_or(Path::new(".")))?;
        temp.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// The overlay has no overwrite dialog. Publish atomically and never replace an existing PNG.
    pub fn save_unique(&self, folder: &Path, name: &str) -> Result<PathBuf, String> {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let mut temp = self.write_temp(folder)?;
        let stem = name.trim_end_matches(".png");
        let mut path = folder.join(name);
        let mut suffix = 2;
        loop {
            match temp.persist_noclobber(&path) {
                Ok(_) => return Ok(path),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    temp = e.file;
                    path = folder.join(format!("{stem} ({suffix}).png"));
                    suffix += 1;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}
