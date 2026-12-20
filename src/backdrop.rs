//! Frame a copy, preserving the editable source and keeping presentation
//! pixels out of source-coordinate tools like crop, OCR and the comparison.
use crate::{Document, State, document::color, ui};
use image::{Pixel, Rgba, RgbaImage};
use rune::{Color, El, TextStyle, col, el, row, spacer, text};
const PRESETS: [(&str, u32, u32); 5] = [
    ("Dusk", 0xffb693, 0x7766b6),
    ("Tide", 0x9fe5dc, 0x3566a6),
    ("Moss", 0xe4edb9, 0x518875),
    ("Paper", 0xf4f3ef, 0xe3e2dd),
    ("Ink", 0x383944, 0x15151c),
];
#[derive(Clone, Copy)]
pub struct Style {
    preset: usize,
    pad: usize,
    rounded: bool,
    shadow: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            preset: 0,
            pad: 1,
            rounded: true,
            shadow: true,
        }
    }
}
impl Style {
    fn geometry(self, w: u32, h: u32) -> (u32, u32, f32) {
        let pad = ((w.max(h) as f32) * [0.035, 0.07, 0.12][self.pad])
            .round()
            .max(8.) as u32;
        let r = if self.rounded {
            (w.min(h) as f32 * 0.036).min(pad as f32 * 0.55)
        } else {
            0.
        };
        (w + 2 * pad, h + 2 * pad, r)
    }
    pub fn render(self, source: &RgbaImage) -> Result<Document, String> {
        let (w, h) = source.dimensions();
        let (a, b, r) = self.geometry(w, h);
        if a > 8192 || b > 8192 {
            return Err("The frame exceeds 8192 pixels. Choose less padding or crop first.".into());
        }
        let p = (a - w) / 2;
        let (_, top, bottom) = PRESETS[self.preset];
        let (top, bottom) = (top.to_be_bytes(), bottom.to_be_bytes());
        let signed = |x: f32, y: f32| {
            let dx = x.abs() - w as f32 / 2. + r;
            let dy = y.abs() - h as f32 / 2. + r;
            dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - r
        };
        let out = RgbaImage::from_fn(a, b, |x, y| {
            let (dx, dy) = (
                x as f32 + 0.5 - a as f32 / 2.,
                y as f32 + 0.5 - b as f32 / 2.,
            );
            let cover = (0.5 - signed(dx, dy)).clamp(0., 1.);
            let mut fg = if x >= p && x < p + w && y >= p && y < p + h {
                source[(x - p, y - p)]
            } else {
                Rgba([0; 4])
            };
            if cover == 1. && fg[3] == 255 {
                return fg;
            }
            let dist = signed(dx, dy - p as f32 * 0.16).max(0.) / (p as f32 * 0.48);
            let shade = if self.shadow {
                1. - 0.33 * (-dist * dist).exp()
            } else {
                1.
            };
            let t = y as f32 / (b - 1) as f32;
            let mut bg = Rgba([255; 4]);
            for i in 0..3 {
                bg[i] = ((top[i + 1] as f32 * (1. - t) + bottom[i + 1] as f32 * t) * shade).round()
                    as u8
            }
            fg[3] = (fg[3] as f32 * cover).round() as u8;
            bg.blend(&fg);
            // The gradient is opaque. Floating-point blending can truncate
            // the resulting alpha to 254 along antialiased corners.
            bg[3] = 255;
            bg
        });
        Ok(Document::from_image(out, "Framed"))
    }
    pub fn view(self, s: &State, w: f32, h: f32, inset: f32) -> El {
        let f = s.current().frame();
        let (a, b, r) = self.geometry(f.w, f.h);
        let scale = ((w - 52.) / a as f32).min((h - 144.) / b as f32);
        let (_, top, bottom) = PRESETS[self.preset];
        let mut bar = row()
            .h(ui::TITLE)
            .w_full()
            .pl((inset + 6.).max(12.))
            .pr(14.)
            .gap(8.)
            .center_y()
            .window_drag();
        let label = |t: &str| text(t).font(TextStyle::new(12., 540.)).color(Color::WHITE);
        for (i, (name, c1, c2)) in PRESETS.into_iter().enumerate() {
            bar = bar.child(
                ui::button(name, name)
                    .help(name)
                    .size(24., 24.)
                    .radius(12.)
                    .gradient(color(c1), color(c2))
                    .border(
                        2.,
                        if self.preset == i {
                            Color::WHITE
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .on_press(move |s: &mut State| {
                        if let Some(style) = &mut s.backdrop {
                            style.preset = i
                        }
                    }),
            );
        }
        let toggle = |key: &'static str, t: &str, on: bool, f: fn(&mut Style)| {
            ui::button(key, key)
                .px(9.)
                .h(28.)
                .fill(Color::WHITE.alpha(if on { 0.14 } else { 0.03 }))
                .child(label(t))
                .on_press(move |s: &mut State| {
                    if let Some(style) = &mut s.backdrop {
                        f(style)
                    }
                })
        };
        bar = bar
            .child(toggle(
                "Padding",
                ["Small", "Medium", "Large"][self.pad],
                true,
                |s| s.pad = (s.pad + 1) % 3,
            ))
            .child(toggle("Corners", "Corners", self.rounded, |s| {
                s.rounded = !s.rounded
            }))
            .child(toggle("Shadow", "Shadow", self.shadow, |s| {
                s.shadow = !s.shadow
            }))
            .child(spacer())
            .child(
                ui::button("cancel-style", "Cancel")
                    .px(8.)
                    .child(label("Cancel"))
                    .on_press(|s: &mut State| s.backdrop = None),
            )
            .child(
                ui::button("create-style", "Create copy")
                    .px(12.)
                    .fill(color(ui::ACCENT))
                    .child(
                        text("Create copy")
                            .font(TextStyle::new(12., 600.))
                            .color(color(ui::DARK)),
                    )
                    .on_press(State::apply_style),
            );
        let p = (a - f.w) as f32 * scale / 2.;
        let mut image = el()
            .absolute(p, p)
            .size(f.w as f32 * scale, f.h as f32 * scale)
            .radius(r * scale);
        if self.shadow {
            image = image.shadow(p * 0.16, p * 0.48, Color::BLACK.alpha(0.33))
        }
        let contents = ui::artwork(s, f, scale).clip_rounded(r * scale);
        let frame = el()
            .size(a as f32 * scale, b as f32 * scale)
            .gradient(color(top), color(bottom))
            .child(image.child(contents));
        col()
            .w_full()
            .h_full()
            .fill(color(ui::PANEL))
            .child(bar)
            .child(
                el().w_full()
                    .h(h - ui::TITLE)
                    .fill(color(ui::DARK))
                    .center()
                    .child(frame),
            )
    }
}
impl State {
    pub fn begin_style(&mut self) {
        if self.home || self.busy.is_some() || self.draft.is_some() {
            return;
        }
        self.clear_selection();
        self.backdrop = Some(Style::default())
    }
    pub fn apply_style(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let Some(style) = self.backdrop.take() else {
            return;
        };
        let doc = self.current().snapshot();
        self.import(move || style.render(&doc.render()?));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 40)]
    fn framed_copies_preserve_the_interior_and_remove_alpha(
        settings: [u8; 2],
        rounded: bool,
        shadow: bool,
        size: [u8; 2],
    ) {
        let style = Style {
            preset: usize::from(settings[0]) % PRESETS.len(),
            pad: usize::from(settings[1] % 3),
            rounded,
            shadow,
        };
        let (w, h) = (1 + u32::from(size[0] % 96), 1 + u32::from(size[1] % 80));
        let image = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([x as u8, y as u8, 13, if x == 0 && w > 1 { 0 } else { 255 }])
        });
        let result = style.render(&image).unwrap().render().unwrap();
        let margin = result.width() - w;
        assert!(margin >= 16 && margin.is_multiple_of(2));
        assert_eq!(result.height() - h, margin);
        assert!(result.pixels().all(|p| p[3] == 255));
        assert_eq!(
            result[(w / 2 + margin / 2, h / 2 + margin / 2)],
            image[(w / 2, h / 2)]
        );
    }

    #[test]
    fn small_rounded_corners_stay_opaque() {
        let src = RgbaImage::from_pixel(19, 19, Rgba([22, 44, 66, 255]));
        let out = Style {
            shadow: false,
            ..Style::default()
        }
        .render(&src)
        .unwrap()
        .render()
        .unwrap();
        assert_eq!(out[(8, 8)][3], 255);
    }

    #[test]
    fn gradient_and_padding_preserve_content_and_flatten_alpha() {
        let src = RgbaImage::from_pixel(100, 50, Rgba([22, 44, 66, 255]));
        let out = Style::default().render(&src).unwrap().render().unwrap();
        assert_eq!(out.dimensions(), (116, 66));
        assert_eq!(out[(12, 12)], src[(4, 4)]);
        assert_ne!(out[(0, 0)], out[(0, 65)]);
        assert_ne!(out[(8, 8)], src[(0, 0)]);
        assert!(out.pixels().all(|p| p[3] == 255));
    }
}
