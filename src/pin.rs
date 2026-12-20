//! Each pinned image is a flattened, independent snapshot. Keep the handle in
//! the owning session so the overlay never retains itself.
use crate::{CardState, State, icons, ui};
use rune::{
    Align, AppHandle, Color, Cx, Drag, El, OverlayHandle, OverlayOptions, OverlayPlacement,
    OverlaySpec, Pixels, ScreenEdge, SurfaceFit, el,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Pins(BTreeMap<u64, OverlayHandle<Pin>>);
impl Pins {
    pub fn hide(&self) -> bool {
        for p in self.0.values() {
            p.hide()
        }
        !self.0.is_empty()
    }
    pub fn restore(&self) {
        for p in self.0.values() {
            p.show()
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Rect {
    fn placement(self) -> OverlayPlacement {
        OverlayPlacement::Rect {
            x: self.x,
            y: self.y,
            width: self.w,
            height: self.h,
        }
    }
    fn transformed(mut self, dx: f32, dy: f32, resize: bool) -> Self {
        if resize {
            let k = ((self.w + dx) / self.w).max((self.h + dy) / self.h);
            let scale = k.clamp(80. / self.w.min(self.h), 1600. / self.w.max(self.h));
            self.w *= scale;
            self.h *= scale;
        } else {
            self.x += dx;
            self.y += dy
        }
        self
    }
}
struct Pin {
    app: AppHandle<State>,
    id: u64,
    image: Pixels,
    rect: Rect,
    grab: Option<([f32; 2], Rect)>,
    alpha: f32,
    hover: bool,
}
impl Pin {
    fn drag(&mut self, d: &Drag, resize: bool) {
        let now = runeshot_macos::pointer();
        if d.phase == rune::Phase::Down {
            self.grab = Some((now, self.rect));
            return;
        }
        let Some(([x, y], start)) = self.grab else {
            return;
        };
        self.rect = if d.cancelled() {
            start
        } else {
            start.transformed(now[0] - x, now[1] - y, resize)
        };
        if d.phase == rune::Phase::Up || d.cancelled() {
            self.grab = None
        }
        let (id, placement) = (self.id, self.rect.placement());
        self.app.update(move |s, _| {
            if let Some(handle) = s.pins.0.get(&id) {
                handle.set_placement(Some(placement))
            }
        });
    }
    fn close(&self) {
        let id = self.id;
        self.app.update(move |s, _| {
            if let Some(handle) = s.pins.0.remove(&id) {
                handle.close()
            }
        });
    }
}
fn view(s: &Pin, cx: &mut Cx<Pin>) -> El {
    let (w, h) = cx.window_size();
    let mut surface = el()
        .size(w, h)
        .hit()
        .on_hover_change(|p: &mut Pin, on, _| p.hover = on)
        .on_drag(|p: &mut Pin, d, _| p.drag(d, false))
        .on_wheel(|p: &mut Pin, e, _| {
            if !e.mods.alt {
                return false;
            }
            p.alpha = (p.alpha + e.dy * 0.005).clamp(0.18, 1.);
            true
        })
        .child(
            el().size(w, h)
                .absolute(0., 0.)
                .pixels_fit(&s.image, SurfaceFit::Fit)
                .fill(Color::BLACK.alpha(0.65))
                .opacity(s.alpha)
                .radius(9.)
                .border(1., Color::WHITE.alpha(0.35)),
        );
    if s.hover {
        surface = surface
            .child(
                ui::button("close-pin", "Close pinned screenshot")
                    .absolute(6., 6.)
                    .size(24., 24.)
                    .radius(12.)
                    .fill(Color::BLACK.alpha(0.66))
                    .hit()
                    .on_press(|p: &mut Pin| p.close())
                    .child(rune::icon(&icons::CLOSE, 15.).color(Color::WHITE)),
            )
            .child(
                el().absolute(w - 26., h - 26.)
                    .size(26., 26.)
                    .hit()
                    .center()
                    .on_drag(|p: &mut Pin, d, _| p.drag(d, true))
                    .child(
                        el().size(12., 12.)
                            .radius(6.)
                            .fill(Color::WHITE)
                            .border(2., Color::BLACK.alpha(0.6)),
                    ),
            );
    }
    surface
}
impl State {
    pub fn pin(&mut self, id: u64) {
        let Some(app) = self.app.clone() else { return };
        let Some(index) = self.preview_index(id) else {
            return;
        };
        let CardState::Ready(_, image) = &self.documents[index].preview else {
            return;
        };
        let image = image.clone();
        let (w, h) = image.size();
        let scale = (500. / w as f32).min(380. / h as f32).min(1.);
        let [x, y] = runeshot_macos::pointer();
        let (w, h) = ((w as f32 * scale).max(80.), (h as f32 * scale).max(80.));
        let [left, top, width, height] = rune::displays()
            .into_iter()
            .map(|d| d.native_bounds().map(|n| n as f32))
            .find(|&[l, t, a, b]| x >= l && x < l + a && y >= t && y < t + b)
            .unwrap_or([0., 0., 1024., 768.]);
        let rect = Rect {
            x: (x - w / 2.).clamp(left, (left + width - w).max(left)),
            y: (y - h / 2.).clamp(top + 28., (top + height - h - 32.).max(top + 28.)),
            w,
            h,
        };
        let panel = app.clone().overlay(move || {
            let spec = OverlaySpec {
                name: "Pinned screenshot",
                size: (w, h),
                edge: ScreenEdge::Top,
                margin: 0.,
                align: Align::Start,
                inset: 0.,
                interactive: true,
                view,
            }
            .options(OverlayOptions {
                placement: Some(rect.placement()),
                exclude_from_capture: true,
                input: rune::OverlayInput::All,
                ..Default::default()
            });
            (
                spec,
                Pin {
                    app,
                    id,
                    image,
                    rect,
                    alpha: 1.,
                    grab: None,
                    hover: false,
                },
            )
        });
        panel.show();
        self.pins.0.insert(id, panel);
        self.retire_preview(index);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 64)]
    fn pin_gestures_keep_the_image_proportional(size: [u8; 2], gestures: Vec<(i16, i16, bool)>) {
        let mut r = Rect {
            x: -20.,
            y: 100.,
            w: 80. + f32::from(size[0]),
            h: 80. + f32::from(size[1]),
        };
        let ratio = r.w / r.h;
        for (dx, dy, resize) in gestures {
            let next = r.transformed(dx.into(), dy.into(), resize);
            if resize {
                assert_eq!((next.x, next.y), (r.x, r.y));
                assert!((next.w / next.h - ratio).abs() < 0.0001);
                assert!(next.w.min(next.h) >= 79.99 && next.w.max(next.h) <= 1600.01);
            } else {
                assert_eq!((next.w, next.h), (r.w, r.h));
                assert_eq!((next.x, next.y), (r.x + f32::from(dx), r.y + f32::from(dy)));
            }
            r = next;
        }
    }

    #[test]
    fn resizing_preserves_ratio_and_moving_keeps_size() {
        let r = Rect {
            x: -300.,
            y: 100.,
            w: 240.,
            h: 120.,
        };
        let m = r.transformed(50., -30., false);
        assert_eq!((m.x, m.y, m.w, m.h), (-250., 70., 240., 120.));
        let z = m.transformed(120., 60., true);
        assert_eq!((z.w, z.h), (360., 180.));
        assert_eq!(z.transformed(-900., -900., true).h, 80.);
    }
}
