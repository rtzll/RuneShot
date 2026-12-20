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
    pub fn overlay(&self, target: &mut image::RgbaImage, x: i64, y: i64) {
        self.image.with_rgba(|w, h, bytes| {
            if let Some(img) = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, bytes) {
                image::imageops::overlay(target, &img, x, y);
            }
        });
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

use crate::State;
pub struct Draft {
    pub index: Option<usize>,
    mark: Mark,
    input: rune::TextEdit,
    backing: bool,
}
impl Draft {
    pub fn view(&self, f: Frame, scale: f32, w: f32, h: f32) -> El {
        let [x, y] = f.map(self.mark.points[0], scale);
        let width = w.min(330.);
        let height = (self.mark.width * scale).clamp(30., 54.);
        rune::row()
            .absolute(x.min(w - width).max(0.), y.min(h - height).max(0.))
            .size(width, height)
            .radius(7.)
            .center_y()
            .fill(crate::document::color(crate::ui::PANEL))
            .border(1., crate::document::color(crate::ui::ACCENT))
            .child(
                rune::text_input(&self.input, rune::TextStyle::new(height * 0.56, 550.))
                    .key("label-field")
                    .single_line()
                    .px(7.)
                    .h(height)
                    .grow(1.)
                    .w(0.)
                    .color(rune::Color::WHITE)
                    .on_edit(|s: &mut State| &mut s.draft.as_mut().unwrap().input),
            )
            .child(
                crate::ui::button("backing", "Toggle text background")
                    .size(30., 28.)
                    .help("Toggle background")
                    .fill(rune::Color::WHITE.alpha(if self.backing { 0.20 } else { 0. }))
                    .child(rune::text("Aa").color(rune::Color::WHITE))
                    .on_press(|s: &mut State| {
                        if let Some(d) = &mut s.draft {
                            d.backing = !d.backing
                        }
                    }),
            )
    }
}
impl State {
    pub fn begin_label(&mut self, mark: Mark, index: Option<usize>, tx: &mut rune::Tx) {
        self.clear_selection();
        let input = rune::TextEdit::new(mark.label.as_ref().map_or("", |l| l.text.as_str()));
        let backing = mark.label.as_ref().is_none_or(|l| l.backing);
        self.draft = Some(Draft {
            mark,
            index,
            input,
            backing,
        });
        tx.focus("label-field", true)
    }
    pub fn finish_label(&mut self) {
        let Some(mut d) = self.draft.take() else {
            return;
        };
        if d.input.text.trim().is_empty() {
            return;
        }
        let Some(label) = Label::new(
            d.input.text.clone(),
            d.mark.width as u32,
            d.mark.rgb,
            false,
            d.backing,
        ) else {
            self.status = "Try a shorter label.".into();
            self.draft = Some(d);
            return;
        };
        let f = self.current().frame();
        let (w, h) = label.size();
        d.mark.points[0][0] = d.mark.points[0][0].min(f.right().saturating_sub(w).max(f.x) as f32);
        d.mark.points[0][1] = d.mark.points[0][1].min(f.bottom().saturating_sub(h).max(f.y) as f32);
        d.mark.label = Some(label);
        self.selection.active = Some(d.index.unwrap_or(self.current().edits.len()));
        self.modify(|doc| {
            if let Some(i) = d.index {
                doc.replace(i, d.mark)
            } else {
                doc.commit(d.mark)
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn white_text_has_a_dark_backing() {
        let label = Label::new("Label".into(), 40, 0xffffff, false, true).unwrap();
        let pixels = label.layer.pixels();
        assert!(pixels.iter().any(|p| p.alpha() > 230 && p.red() < 30));
        assert!(pixels.iter().any(|p| p.alpha() > 230 && p.red() > 230));
    }
    #[test]
    fn export_commits_the_draft_or_keeps_an_invalid_draft_editable() {
        let mut s = State::new();
        s.insert(s.sample.clone());
        let generation = s.edit_generation;
        s.draft = Some(Draft {
            index: None,
            mark: Mark::start(Tool::Text, 0xffffff, 38., [100., 100.]),
            input: rune::TextEdit::new("x".repeat(4097)),
            backing: true,
        });
        assert!(!s.accepts_overlay(generation));
        assert!(!s.ready_to_export());
        assert!(s.current().edits.is_empty());
        s.draft.as_mut().unwrap().input = rune::TextEdit::new("Final");
        assert!(s.ready_to_export());
        assert!(s.draft.is_none());
        assert!(!s.accepts_overlay(generation));
        assert_eq!(s.current().edits[0].label.as_ref().unwrap().text, "Final");
        assert!(s.ready_to_export());
        assert_eq!(s.current().edits.len(), 1);
    }
    #[test]
    fn retyping_a_label_is_one_undoable_change() {
        let mut s = State::new();
        s.insert(s.sample.clone());
        let mark = Mark::start(Tool::Text, 0xffffff, 38., [100., 100.]);
        s.draft = Some(Draft {
            index: None,
            mark,
            input: rune::TextEdit::new("Hello"),
            backing: true,
        });
        s.finish_label();
        let old = s.current().edits[0].clone();
        s.draft = Some(Draft {
            index: Some(0),
            mark: old,
            input: rune::TextEdit::new("Hello world"),
            backing: false,
        });
        s.finish_label();
        assert_eq!(s.current().edits.len(), 1);
        assert_eq!(
            s.current().edits[0].label.as_ref().unwrap().text,
            "Hello world"
        );
        s.edit(crate::Document::undo);
        assert_eq!(s.current().edits[0].label.as_ref().unwrap().text, "Hello");
    }
}
