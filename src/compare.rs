//! A comparison is an editor overlay, never part of an export.
use crate::{Document, Job, State};
use rune::{Color, El, Pixels, SurfaceFit, el};
pub struct Comparison {
    before: Pixels,
    pub split: f32,
}
impl Comparison {
    pub fn new(doc: &Document) -> Result<Self, String> {
        let image = doc.render()?;
        let before = Pixels::new();
        before.set(image.width(), image.height(), image.into_raw());
        Ok(Self { before, split: 0.5 })
    }
    pub fn scrub(&mut self, x: f32, w: f32) {
        self.split = (x / w.max(1.)).clamp(0., 1.)
    }
    pub fn view(&self, w: f32, h: f32) -> El {
        let x = self.split * w;
        el().size(w, h)
            .absolute(0., 0.)
            .child(
                el().absolute(0., 0.)
                    .size(x, h)
                    .clip_rounded(0.)
                    .fill(crate::document::color(0x34343b))
                    .child(
                        el().absolute(0., 0.)
                            .size(w, h)
                            .pixels_fit(&self.before, SurfaceFit::Fill),
                    ),
            )
            .child(
                el().absolute(x - 1., 0.)
                    .size(2., h)
                    .fill(Color::WHITE)
                    .shadow(0., 4., Color::BLACK.alpha(0.55)),
            )
            .child(
                el().absolute(x - 15., h / 2. - 15.)
                    .size(30., 30.)
                    .radius(15.)
                    .fill(Color::WHITE)
                    .shadow(2., 6., Color::BLACK.alpha(0.3))
                    .center()
                    .child(rune::text("↔").color(Color::BLACK)),
            )
    }
}
impl State {
    pub fn previous_match(&self) -> Option<&Document> {
        let current = &self.documents[self.index];
        let f = current.doc.frame();
        self.documents[self.index + 1..]
            .iter()
            .find(|e| {
                let other = e.doc.frame();
                (current.area.is_none() || current.area == e.area)
                    && (f.w, f.h) == (other.w, other.h)
            })
            .map(|e| &e.doc)
    }
    pub fn compare_previous(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let active = self.compare.is_some();
        self.clear_selection();
        self.status.clear();
        if active {
            return;
        }
        let Some(doc) = self.previous_match().map(Document::snapshot) else {
            self.status = "No earlier capture matches this area.".into();
            return;
        };
        let Some(app) = self.app.clone() else { return };
        let token = self.edit_generation;
        self.busy = Some(Job::Import);
        std::thread::spawn(move || {
            let result = Comparison::new(&doc);
            app.update(move |s, _| {
                s.busy = None;
                if !s.accepts_overlay(token) {
                    return;
                }
                match result {
                    Ok(c) => {
                        s.compare = Some(c);
                        s.status =
                            "Before   /   After     ·     Drag to compare     ·     Esc to finish"
                                .into()
                    }
                    Err(e) => s.status = e,
                }
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 48)]
    fn comparison_skips_mismatched_captures_and_cannot_change_the_export(
        widths: [u8; crate::HISTORY],
        index: u8,
        drag: i16,
    ) {
        let make = |i: usize| {
            Document::from_image(
                image::RgbaImage::from_pixel(
                    1 + u32::from(widths[i] % 3),
                    3,
                    image::Rgba([i as u8, 4, 5, 255]),
                ),
                "Compare",
            )
        };
        let mut s = State::with_sample(make(0));
        for i in 0..widths.len() {
            s.insert(make(i));
        }
        let current = usize::from(index) % widths.len();
        s.switch((widths.len() - 1 - current) as isize);
        let before = s.current().png().unwrap();
        let wanted = (0..current)
            .rev()
            .find(|&j| widths[j] % 3 == widths[current] % 3);
        let found = s.previous_match();
        assert_eq!(found.is_some(), wanted.is_some());
        if let Some(doc) = found {
            assert_eq!(doc.render().unwrap()[(0, 0)][0] as usize, wanted.unwrap());
            let mut c = Comparison::new(doc).unwrap();
            c.scrub(drag as f32, 160.);
            assert!((0.0..=1.0).contains(&c.split));
            s.compare = Some(c);
            assert_eq!(s.current().png().unwrap(), before);
            s.switch(1);
            assert!(s.compare.is_none());
        }
    }

    #[test]
    fn compares_only_equal_frames_and_never_changes_export() {
        let mut s = State::new();
        s.insert(s.sample.clone());
        assert!(s.previous_match().is_none());
        s.insert(Document::decode(crate::tests::PNG, "Other").unwrap());
        assert!(s.previous_match().is_none());
        s.insert(s.sample.clone());
        let mut c = Comparison::new(s.previous_match().unwrap()).unwrap();
        c.scrub(-12., 100.);
        assert_eq!(c.split, 0.);
        c.scrub(200., 100.);
        assert_eq!(c.split, 1.);
        s.compare = Some(c);
        assert!(!s.current().can_undo());
        s.switch(1);
        assert!(s.compare.is_none());
    }
}
