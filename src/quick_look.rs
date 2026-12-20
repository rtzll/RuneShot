use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use rune::{
    Align, App, Color, Cx, DisplayTarget, El, OverlayHandle, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, Pixels, ScreenEdge, SurfaceFit, el,
};
use runeshot_macos::SpaceWatch;

use crate::{CardState, State};

type Image = Option<Pixels>;

pub struct QuickLook {
    window: OverlayHandle<Image>,
    watch: Option<(u64, SpaceWatch)>,
    showing: Rc<Cell<bool>>,
}

impl QuickLook {
    pub fn attach(app: &mut App<State>) -> OverlayHandle<Image> {
        let spec = OverlaySpec {
            name: "Quick Look",
            size: (800., 600.),
            edge: ScreenEdge::Top,
            margin: 0.,
            align: Align::Center,
            inset: 0.,
            interactive: false,
            view,
        }
        .options(OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            input: OverlayInput::None,
            display: DisplayTarget::UnderPointer,
            exclude_from_capture: true,
            ..Default::default()
        })
        .release_gpu_when_hidden();
        app.overlay(spec, None)
    }

    pub fn new(window: OverlayHandle<Image>) -> Self {
        Self {
            window,
            watch: None,
            showing: Rc::default(),
        }
    }

    fn arm(&mut self, id: u64, image: Pixels, app: rune::AppHandle<State>) {
        if self.watch.as_ref().is_some_and(|(active, _)| *active == id) {
            return;
        }
        self.stop();
        let window = self.window.clone();
        let showing = self.showing.clone();
        let watch = SpaceWatch::start(move |down, pin| {
            if pin {
                app.update(move |s, _| s.pin(id));
                return;
            }
            if showing.replace(down) == down {
                return;
            }
            if down {
                let pixels = image.clone();
                window.update(move |state, _| *state = Some(pixels));
                window.fade_in(Duration::from_millis(100));
            } else {
                window.fade_out(Duration::from_millis(80));
                window.after_hidden(|state, _| *state = None);
            }
        });
        self.watch = watch.map(|watch| (id, watch));
    }

    fn stop(&mut self) {
        self.watch = None;
        if self.showing.replace(false) {
            self.window.hide();
            self.window.after_hidden(|state, _| *state = None);
        }
    }
}

impl State {
    pub fn hover_card(&mut self, id: u64, inside: bool) {
        let Some(look) = &mut self.look else { return };
        if !inside {
            // Moving straight between two cards can deliver the old leave last.
            if look.watch.as_ref().is_some_and(|(active, _)| *active == id) {
                look.stop();
            }
        } else if self.previews_visible {
            for entry in &self.documents {
                if let CardState::Ready(active, image) = &entry.preview
                    && *active == id
                {
                    if let Some(app) = self.app.clone() {
                        look.arm(id, image.clone(), app);
                    }
                    break;
                }
            }
        }
    }

    pub fn sync_look(&mut self, visible: bool) {
        if let Some(look) = &mut self.look
            && let Some((id, _)) = &look.watch
            && (!visible || !self.documents.iter().any(|e| e.preview.id() == Some(*id)))
        {
            look.stop();
        }
    }
}

fn fit((w, h): (u32, u32), (width, height): (f32, f32)) -> (f32, f32) {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let scale = (width * 0.82 / w).min(height * 0.82 / h).min(2.);
    (w * scale, h * scale)
}

fn view(image: &Image, cx: &mut Cx<Image>) -> El {
    let size = cx.window_size();
    let Some(image) = image else { return el() };
    let (w, h) = fit(image.size(), size);
    el().size(size.0, size.1)
        .center()
        .fill(Color::BLACK.alpha(0.26))
        .child(
            el().size(w, h)
                .radius(9.)
                .fill(Color::BLACK.alpha(0.9))
                .pixels_fit(image, SurfaceFit::Fit)
                .border(1., Color::WHITE.alpha(0.23))
                .shadow(8., 28., Color::BLACK.alpha(0.39)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 64)]
    fn quick_look_stays_in_bounds_on_any_display(image: [u16; 2], display: [u16; 2]) {
        let [w, h] = image.map(|n| u32::from(n).max(1));
        let [width, height] = display.map(|n| f32::from(n).max(1.));
        let (x, y) = fit((w, h), (width, height));
        assert!(x > 0. && x <= width * 0.82 + 0.01 && x <= 2. * w as f32);
        assert!(y > 0. && y <= height * 0.82 + 0.01 && y <= 2. * h as f32);
        assert!((x / w as f32 - y / h as f32).abs() < 0.00001);
    }

    #[test]
    fn large_images_fit_both_axes_and_tiny_crops_keep_their_shape() {
        for (w, h) in [(4000, 1000), (600, 2100), (1280, 720), (1, 5)] {
            let (x, y) = fit((w, h), (1200., 900.));
            assert!(x <= 984.1 && y <= 738.1);
            assert!((x / y - w as f32 / h as f32).abs() < 0.001);
        }
    }
}
