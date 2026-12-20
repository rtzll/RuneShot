//! Compose in selection order without resizing, recompressing, or modifying inputs.
use crate::{Document, Job, State, capture::Shot};
use image::{Rgba, RgbaImage};
#[derive(Clone, Copy, Default)]
enum Flow {
    #[default]
    Vertical,
    Horizontal,
    Grid,
}
#[derive(Clone, Copy, Default)]
pub struct Layout {
    flow: Flow,
    pub gap: u32,
    background: usize,
}
impl Layout {
    pub fn name(self) -> &'static str {
        match self.flow {
            Flow::Vertical => "Vertical",
            Flow::Horizontal => "Across",
            Flow::Grid => "Grid",
        }
    }
    pub fn icon(self) -> &'static str {
        match self.flow {
            Flow::Vertical => "↕",
            Flow::Horizontal => "↔",
            Flow::Grid => "⊞",
        }
    }
    pub fn background(self) -> &'static str {
        ["Transparent", "White", "Charcoal"][self.background]
    }
    pub fn cycle(&mut self, mods: rune::Mods) {
        if mods.alt {
            self.background = (self.background + 1) % 3
        } else if mods.shift {
            self.gap = (self.gap + 8) % 40
        } else {
            self.flow = match self.flow {
                Flow::Vertical => Flow::Horizontal,
                Flow::Horizontal => Flow::Grid,
                Flow::Grid => Flow::Vertical,
            }
        }
    }
    fn compose(self, docs: &[Document]) -> Result<Document, String> {
        if !(2..=crate::HISTORY).contains(&docs.len()) {
            return Err("Select two or more images.".into());
        }
        let cols = match self.flow {
            Flow::Horizontal => docs.len(),
            Flow::Vertical => 1,
            Flow::Grid => 2,
        };
        let rows = docs.len().div_ceil(cols);
        let mut widths = vec![0; cols];
        let mut heights = vec![0; rows];
        for (i, d) in docs.iter().enumerate() {
            let f = d.frame();
            widths[i % cols] = widths[i % cols].max(f.w);
            heights[i / cols] = heights[i / cols].max(f.h);
        }
        let length =
            |sizes: &[u32]| sizes.iter().sum::<u32>() + self.gap * (sizes.len() as u32 - 1);
        let (w, h) = (length(&widths), length(&heights));
        if w > 8192 || h > 8192 {
            return Err("Combined image exceeds 8192 pixels. Try a different arrangement.".into());
        }
        let bg = [[0; 4], [255; 4], [26, 26, 32, 255]][self.background];
        let mut image = RgbaImage::from_pixel(w, h, Rgba(bg));
        for (i, d) in docs.iter().enumerate() {
            let input = d.render()?;
            let position = |sizes: &[u32], idx: usize, n: u32| {
                i64::from(
                    sizes[..idx].iter().sum::<u32>() + self.gap * idx as u32 + (sizes[idx] - n) / 2,
                )
            };
            let x = position(&widths, i % cols, input.width());
            let y = position(&heights, i / cols, input.height());
            image::imageops::overlay(&mut image, &input, x, y);
        }
        Ok(Document::from_image(image, "Combined"))
    }
}
impl State {
    pub fn combine(&mut self, ids: Vec<u64>, layout: Layout) {
        if self.busy.is_some() {
            return;
        }
        let Some(app) = self.app.clone() else { return };
        let Some(docs) = ids
            .iter()
            .map(|&id| {
                self.preview_index(id)
                    .map(|i| self.documents[i].doc.snapshot())
            })
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        self.busy = Some(Job::Import);
        std::thread::spawn(move || {
            let result = layout.compose(&docs).and_then(|doc| {
                Ok(Shot {
                    png: doc.png()?,
                    doc,
                })
            });
            app.update(move |s, _| {
                s.busy = None;
                if !ids.iter().all(|id| s.preview_index(*id).is_some()) {
                    return;
                }
                match result {
                    Ok(shot) => s.captured(shot),
                    Err(msg) => {
                        s.status = msg;
                        if let Some(app) = &s.app {
                            app.open();
                        }
                    }
                }
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 48)]
    fn layout_keeps_every_input_pixel_once(
        count: u8,
        sizes: [[u8; 2]; crate::HISTORY],
        mode: u8,
        gap: u8,
        bg: u8,
    ) {
        let n = 2 + usize::from(count) % (crate::HISTORY - 1);
        let palette = |i: usize| Rgba([i as u8, 77, 123, 255]);
        let docs: Vec<_> = sizes[..n]
            .iter()
            .enumerate()
            .map(|(i, [w, h])| {
                let img =
                    RgbaImage::from_pixel(1 + u32::from(w % 23), 1 + u32::from(h % 19), palette(i));
                Document::from_image(img, "Sample")
            })
            .collect();
        let layout = Layout {
            flow: [Flow::Horizontal, Flow::Vertical, Flow::Grid][usize::from(mode % 3)],
            gap: u32::from(gap % 5) * 8,
            background: usize::from(bg % 3),
        };
        let out = layout.compose(&docs).unwrap().render().unwrap();
        let mut previous = None;
        for (i, d) in docs.iter().enumerate() {
            let (w, h) = d.source.size();
            let mut matching = out.enumerate_pixels().filter(|(_, _, p)| **p == palette(i));
            let (x, y, _) = matching.next().expect("missing capture");
            assert_eq!(1 + matching.count(), (w * h) as usize);
            assert_eq!(out[(x + w - 1, y + h - 1)], palette(i));
            if let Some((l, t)) = previous {
                match layout.flow {
                    Flow::Horizontal => assert!(x > l),
                    Flow::Vertical => assert!(y > t),
                    Flow::Grid if i % 2 == 0 => assert!(y > t),
                    Flow::Grid => assert!(x > l),
                }
            }
            previous = Some((x, y));
        }
    }

    #[test]
    fn arrangement_preserves_order_spacing_and_empty_cells() {
        let docs: Vec<_> = (1..=3)
            .map(|n| {
                Document::from_image(RgbaImage::from_pixel(5, 3, Rgba([n, 0, 0, 255])), "Test")
            })
            .collect();
        for (flow, size) in [
            (Flow::Vertical, (5, 13)),
            (Flow::Horizontal, (19, 3)),
            (Flow::Grid, (12, 8)),
        ] {
            let out = Layout {
                flow,
                gap: 2,
                background: 0,
            }
            .compose(&docs)
            .unwrap()
            .render()
            .unwrap();
            assert_eq!(out.dimensions(), size);
            assert_eq!(out[(0, 0)][0], 1);
            if matches!(flow, Flow::Grid) {
                assert_eq!(out[(7, 0)][0], 2);
                assert_eq!(out[(0, 5)][0], 3);
                assert_eq!(out[(7, 5)][3], 0)
            }
        }
    }
}
