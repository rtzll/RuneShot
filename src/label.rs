//! Cached glyphs use identical pixels in the live canvas and flattened image.
use crate::document::{Frame, Mark, Tool};
use rune::{El, Pixels, SurfaceFit, el};
use std::sync::Arc;
use tiny_skia as sk;

#[derive(Clone)]
pub struct Label {
    pub text: String,
    pub backing: bool,
    image: Pixels,
    layer: Arc<sk::Pixmap>,
}
impl Label {
    pub fn new(text: String, height: u32, rgb: u32, marker: bool, backing: bool) -> Option<Self> {
        let height = height.clamp(8, 512);
        let (w, bytes) = runeshot_macos::line(&text, height, rgb, marker, backing)?;
        let layer = sk::Pixmap::from_vec(bytes, sk::IntSize::from_wh(w, height)?)?;
        let image = Pixels::new();
        let data = layer
            .pixels()
            .iter()
            .flat_map(|p| {
                let p = p.demultiply();
                [p.red(), p.green(), p.blue(), p.alpha()]
            })
            .collect::<Vec<_>>();
        image.set(w, height, data);
        Some(Self {
            text,
            backing,
            image,
            layer: Arc::new(layer),
        })
    }
    pub fn size(&self) -> (u32, u32) {
        self.image.size()
    }
    pub fn draw(&self, target: &mut sk::Pixmap, x: i32, y: i32) {
        target.draw_pixmap(
            x,
            y,
            self.layer.as_ref().as_ref(),
            &sk::PixmapPaint::default(),
            sk::Transform::identity(),
            None,
        );
    }
}
impl Mark {
    pub fn label_view(&self, frame: Frame, scale: f32) -> Option<El> {
        let label = self.label.as_ref()?;
        let [x, y] = frame.map(self.points[0], scale);
        let (w, h) = label.size();
        Some(
            el().absolute(x, y)
                .size(w as f32 * scale, h as f32 * scale)
                .pixels_fit(&label.image, SurfaceFit::Fill),
        )
    }
    pub fn number(&mut self, n: usize) {
        let text = n.to_string();
        if self
            .label
            .as_ref()
            .is_some_and(|l| l.text == text && l.backing)
        {
            return;
        }
        self.label = Label::new(text, self.width.round() as u32, self.rgb, true, true);
    }
}
pub fn renumber(edits: &mut [Mark]) {
    for (i, m) in edits
        .iter_mut()
        .filter(|m| m.tool == Tool::Number)
        .enumerate()
    {
        m.number(i + 1)
    }
}
