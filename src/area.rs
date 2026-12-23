//! Pick in local display points. Only screencapture needs global coordinates.
use std::sync::mpsc;
use std::time::Duration;

use rune::{
    Align, AppHandle, Availability, Color, Cx, DisplayTarget, Drag, El, Key, KeyPolicy,
    NativeDisplayId, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec,
    Phase, ScreenEdge, Tx, el,
};

use crate::{
    State,
    document::{Frame, Point, color},
    icons,
    selection::Selection,
    ui,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    id: NativeDisplayId,
    origin: (i32, i32),
    size: (u32, u32),
    scale: f32,
}

pub fn screens() -> Vec<Screen> {
    rune::displays()
        .into_iter()
        .filter_map(|display| {
            let [x, y, w, h] = display.native_bounds();
            Some(Screen {
                id: display.native_id()?,
                origin: (x as i32, y as i32),
                size: (w as u32, h as u32),
                scale: display.scale as f32,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    screen: Screen,
    frame: Frame,
}

impl Area {
    pub fn display_index(self, screens: &[Screen]) -> Option<usize> {
        screens.iter().position(|s| *s == self.screen)
    }
    pub fn flag(self) -> String {
        let Frame { x, y, w, h } = self.frame;
        let (left, top) = self.screen.origin;
        format!("-R{},{},{w},{h}", left + x as i32, top + y as i32)
    }

    pub fn resolve(self, screens: &[Screen]) -> Option<Self> {
        let screen = screens.iter().find(|s| s.id == self.screen.id)?;
        (self.frame.right() <= screen.size.0 && self.frame.bottom() <= screen.size.1).then_some(
            Self {
                screen: *screen,
                ..self
            },
        )
    }
}

type Pick = Result<Option<Area>, String>;

struct Picker {
    screen: Screen,
    precision: bool,
    pointer: Option<Point>,
    frozen: Option<rune::Pixels>,
    selection: Selection,
    start: Option<(Point, Option<Frame>)>,
    rect: Option<Frame>,
    result: mpsc::Sender<Pick>,
}

impl Picker {
    fn new(screen: Screen, precision: bool, result: mpsc::Sender<Pick>) -> Self {
        Self {
            screen,
            precision,
            pointer: None,
            frozen: None,
            selection: Selection::default(),
            start: None,
            rect: None,
            result,
        }
    }

    fn cancel(&self) {
        let _ = self.result.send(Ok(None));
    }

    fn confirm(&self) {
        if let Some(frame) = self.rect {
            let _ = self.result.send(Ok(Some(Area {
                screen: self.screen,
                frame,
            })));
        }
    }

    fn bounds(&self) -> Frame {
        Frame {
            x: 0,
            y: 0,
            w: self.screen.size.0,
            h: self.screen.size.1,
        }
    }

    fn key(&mut self, ev: &rune::KeyEvent, _: &mut Tx) -> bool {
        if ev.key == Key::Escape {
            self.cancel();
            return true;
        }
        let Some(rect) = self.rect else { return false };
        if !self.precision || self.start.is_some() {
            return false;
        }
        let d = if ev.mods.shift { 10. } else { 1. };
        let delta = match ev.key {
            Key::Enter => {
                self.confirm();
                return true;
            }
            Key::Left => [-d, 0.],
            Key::Right => [d, 0.],
            Key::Up => [0., -d],
            Key::Down => [0., d],
            _ => return false,
        };
        self.rect = Some(rect.adjusted(self.bounds(), None, delta));
        self.selection.hover = None;
        true
    }

    fn hover(&mut self, p: rune::PointerEvent, tx: &mut Tx) {
        if self.precision && self.rect.is_none() && self.frozen.is_some() {
            self.pointer = Some([p.x, p.y]);
            return;
        }
        if !self.precision || p.pressing {
            tx.live_only();
            return;
        }
        let hit = self.rect.and_then(|r| r.hit(0, [p.x, p.y], 1.));
        if self.selection.hover == hit {
            tx.live_only();
        }
        self.selection.hover = hit;
    }

    fn drag(&mut self, d: &mut Drag, _: &mut Tx) {
        if d.cancelled() {
            self.cancel();
            return;
        }
        let p = [d.x.round().clamp(0., d.w), d.y.round().clamp(0., d.h)];
        self.pointer = Some(p);
        if d.phase == Phase::Down {
            self.start = Some((p, self.rect));
            self.selection.adjusting = self.rect.and_then(|r| r.hit(0, p, 1.));
            self.selection.hover = None;
        }
        let Some((start, original)) = self.start else {
            return;
        };
        let frame = match (original, self.selection.adjusting) {
            (Some(rect), Some(hit)) => rect.adjusted(
                self.bounds(),
                hit.corner,
                [p[0] - start[0], p[1] - start[1]],
            ),
            _ => Frame::between(start, p),
        };
        self.rect = (frame.w > 0 && frame.h > 0).then_some(frame);
        if d.phase == Phase::Up {
            self.start = None;
            self.selection.adjusting = None;
            if self.precision {
                self.rect = self.rect.or(original);
                self.selection.hover = self.rect.and_then(|r| r.hit(0, p, 1.));
            } else if self.rect.is_some() {
                self.confirm();
            } else {
                self.cancel();
            }
        }
    }
}

fn loupe_position(p: Point, size: Point) -> Point {
    std::array::from_fn(|i| {
        if p[i] + 112. < size[i] {
            p[i] + 20.
        } else {
            (p[i] - 112.).max(0.)
        }
    })
}
fn loupe(image: &rune::Pixels, p: Point, size: Point) -> El {
    let [x, y] = loupe_position(p, size);
    let sample = rune::Pixels::new();
    image.with_rgba(|w, h, bytes| {
        let cx = (p[0] / size[0] * w as f32).round() as i32;
        let cy = (p[1] / size[1] * h as f32).round() as i32;
        let mut data = Vec::with_capacity(900);
        for j in -7..=7 {
            for i in -7..=7 {
                let col = (cx + i).clamp(0, w as i32 - 1) as u32;
                let row = (cy + j).clamp(0, h as i32 - 1) as u32;
                let offset = ((row * w + col) * 4) as usize;
                data.extend_from_slice(&bytes[offset..offset + 4])
            }
        }
        sample.set(15, 15, data);
    });
    el().key("pixel-loupe")
        .absolute(x, y)
        .size(90., 90.)
        .paint_order(5)
        .radius(15.)
        .pixels_fit(&sample, rune::SurfaceFit::Fill)
        .image_filter(rune::ImageFilter::Nearest)
        .border(1., Color::WHITE.alpha(0.85))
        .shadow(4., 12., Color::BLACK.alpha(0.4))
        .child(
            el().absolute(40., 40.)
                .size(10., 10.)
                .border(1., Color::BLACK),
        )
        .child(
            el().absolute(41., 41.)
                .size(8., 8.)
                .border(1., Color::WHITE),
        )
}
fn toolbar(w: f32, h: f32, r: Frame) -> El {
    let x = (r.x as f32 + r.w as f32 / 2. - 71.).clamp(6., (w - 148.).max(6.));
    let below = r.bottom() as f32 + 14.;
    let y = if below + 46. <= h {
        below
    } else if r.y > 95 {
        r.y as f32 - 86.
    } else {
        h - 54.
    };
    rune::row()
        .key("picker-actions")
        .absolute(x, y)
        .size(142., 40.)
        .radius(13.)
        .center()
        .gap(5.)
        .fill(color(ui::DARK).alpha(0.94))
        .border(0.75, Color::WHITE.alpha(0.24))
        .shadow(3., 10., Color::BLACK.alpha(0.30))
        .child(
            ui::button("cancel-area", "Cancel selection")
                .size(30., 30.)
                .hit()
                .child(rune::icon(&icons::CLOSE, 15.).color(Color::WHITE))
                .on_press(|s: &mut Picker| s.cancel()),
        )
        .child(
            ui::button("confirm-area", "Capture selection")
                .size(96., 30.)
                .hit()
                .fill(color(ui::ACCENT))
                .child(
                    rune::text("Capture  ↩")
                        .font(rune::TextStyle::new(13., 600.))
                        .color(color(ui::DARK)),
                )
                .on_press(|s: &mut Picker| s.confirm()),
        )
}

fn view(s: &Picker, cx: &mut Cx<Picker>) -> El {
    let (w, h) = cx.window_size();
    picker(s, w, h)
}

fn picker(s: &Picker, w: f32, h: f32) -> El {
    let surface = el()
        .key("area")
        .size(w, h)
        .hit()
        .cursor(s.selection.cursor())
        .on_pointer_move_local(Picker::hover)
        .on_secondary_press(|s: &mut Picker, _, _| s.cancel())
        .on_drag(Picker::drag);
    let mut root = el().size(w, h);
    if let Some(image) = &s.frozen {
        root = root.child(
            el().absolute(0., 0.)
                .size(w, h)
                .pixels_fit(image, rune::SurfaceFit::Fill),
        );
    }
    let mut root = root.child(surface);
    if let (Some(p), Some(img)) = (s.pointer, &s.frozen)
        && (s.start.is_some() || s.precision && s.rect.is_none())
    {
        root = root.child(loupe(img, p, [w, h]));
    }
    if let Some(rect) = s.rect {
        let Frame { x, y, w: a, h: b } = rect;
        let scale = s.screen.scale;
        root = root.child(
            ui::marquee(
                w,
                h,
                [x as f32, y as f32, a as f32, b as f32],
                (
                    (a as f32 * scale).round() as u32,
                    (b as f32 * scale).round() as u32,
                ),
            )
            .key("selected-area"),
        );
        if s.precision && s.start.is_none() {
            root = root.child(toolbar(w, h, rect));
        }
        root
    } else {
        let hint = if s.precision {
            "Drag to select    ·    Adjust before capture"
        } else {
            "Drag to capture    ·    Esc to cancel"
        };
        let width = if s.precision { 266. } else { 224. };
        root.child(
            el().absolute(0., 0.)
                .size(w, h)
                .fill(color(0x101124).alpha(0.18)),
        )
        .child(
            el().absolute((w - width) * 0.5, 48.)
                .size(width, 32.)
                .radius(16.)
                .fill(color(ui::DARK).alpha(0.88))
                .border(0.5, Color::WHITE.alpha(0.22))
                .center()
                .child(
                    rune::text(hint)
                        .font(rune::TextStyle::new(12., 520.))
                        .color(Color::WHITE),
                ),
        )
    }
}

pub fn freeze(screens: &[Screen]) -> Result<Vec<rune::Pixels>, String> {
    if !runeshot_macos::can_freeze() {
        return Ok(vec![]);
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = screens
            .iter()
            .map(|screen| {
                scope.spawn(move || {
                    let NativeDisplayId::MacOS(id) = screen.id else {
                        return Err("Unknown display.");
                    };
                    let w = (screen.size.0 as f32 * screen.scale).round() as u32;
                    let h = (screen.size.1 as f32 * screen.scale).round() as u32;
                    let data = runeshot_macos::snapshot(id, w, h, None)
                        .ok_or("Couldn’t freeze the screen. Check Screen Recording access.")?;
                    let pixels = rune::Pixels::new();
                    pixels.set(w, h, data);
                    Ok(pixels)
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| {
                w.join()
                    .unwrap_or(Err("Screen capture interrupted."))
                    .map_err(str::to_owned)
            })
            .collect()
    })
}

impl Area {
    pub fn sample(self) -> Result<image::RgbaImage, String> {
        let NativeDisplayId::MacOS(id) = self.screen.id else {
            return Err("Unknown display.".into());
        };
        let Frame { x, y, w, h } = self.frame;
        let size = |length| (length as f32 * self.screen.scale).round() as u32;
        let (width, height) = (size(w), size(h));
        runeshot_macos::snapshot(id, width, height, Some([x, y, w, h]))
            .and_then(|bytes| image::RgbaImage::from_raw(width, height, bytes))
            .ok_or_else(|| {
                "Couldn’t read this area. Check the display and Screen Recording access.".into()
            })
    }
    pub fn crop(
        self,
        pixels: &rune::Pixels,
        label: &'static str,
    ) -> Result<crate::capture::Shot, String> {
        let image = self.extract(pixels)?;
        let png = crate::Document::encode_png(&image)?;
        Ok(crate::capture::Shot {
            doc: crate::Document::from_image(image, label),
            png,
        })
    }
    pub fn extract(self, pixels: &rune::Pixels) -> Result<image::RgbaImage, String> {
        pixels
            .with_rgba(|w, h, bytes| {
                let x = |p: u32| (p as u64 * w as u64 / self.screen.size.0 as u64) as u32;
                let y = |p: u32| (p as u64 * h as u64 / self.screen.size.1 as u64) as u32;
                let rect = self.frame;
                let (left, top) = (x(rect.x), y(rect.y));
                let (right, bottom) = (x(rect.right()), y(rect.bottom()));
                if right > w || bottom > h || right <= left || bottom <= top {
                    return None;
                }
                let mut out = image::RgbaImage::new(right - left, bottom - top);
                for (i, dst) in out
                    .chunks_exact_mut((right - left) as usize * 4)
                    .enumerate()
                {
                    let offset = ((top as usize + i) * w as usize + left as usize) * 4;
                    dst.copy_from_slice(&bytes[offset..offset + dst.len()]);
                }
                Some(out)
            })
            .flatten()
            .ok_or_else(|| "Invalid area selection.".to_string())
    }
}
pub fn pick(
    app: &AppHandle<State>,
    screens: &[Screen],
    frozen: &[rune::Pixels],
    precision: bool,
) -> Pick {
    if screens.is_empty() {
        return Err("No display available for area selection.".into());
    }
    let (tx, rx) = mpsc::channel();
    let mut panels = Vec::new();
    for (i, &screen) in screens.iter().enumerate() {
        let image = frozen.get(i).cloned();
        let result = tx.clone();
        let panel = app.overlay(move || {
            let spec = OverlaySpec::new(
                "Select area",
                (screen.size.0 as f32, screen.size.1 as f32),
                view,
            )
            .edge(ScreenEdge::Top)
            .align(Align::Start)
            .interactive(true)
            .options(OverlayOptions {
                placement: Some(OverlayPlacement::FullScreen),
                display: DisplayTarget::Native(screen.id),
                level: OverlayLevel::AboveOverlays,
                input: OverlayInput::All,
                keys: KeyPolicy::OnDemand,
                exclude_from_capture: true,
                ..Default::default()
            })
            .on_key(Picker::key)
            .on_focus(|s, focused, _| {
                // Starting on another display retires this display's selection.
                if !focused && s.start.is_none() {
                    s.rect = None;
                    s.selection = Selection::default();
                }
            })
            .on_availability(|s, availability, _| {
                if availability == Availability::Unavailable {
                    let _ = s.result.send(Err("Area selection is unavailable.".into()));
                }
            });
            let mut picker = Picker::new(screen, precision, result);
            picker.frozen = image;
            (spec, picker)
        });
        panel.show();
        panels.push(panel);
    }
    drop(tx);
    // Escape also works before the first click. A click gives keys to that display.
    panels[0].request_keys();
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--check-picker") {
        use rune::{PointerButton, PointerInput};
        let p = &panels[0];
        // Rune drops injected events before the overlay is visible. Synchronize
        // with real frames so the probe also works during a cold GPU start.
        let presented = || {
            let (done, ready) = mpsc::channel();
            p.after_presented(move |_, outcome, _| {
                let _ = done.send(outcome.is_presented());
            });
            assert_eq!(ready.recv_timeout(Duration::from_secs(3)), Ok(true));
        };
        presented();
        p.send_pointer(PointerInput::move_to(140., 200.));
        p.send_pointer(PointerInput::down(140., 200., PointerButton::Primary));
        presented();
        p.send_pointer(PointerInput::move_to(380., 360.));
        presented();
        p.send_pointer(PointerInput::up(380., 360., PointerButton::Primary));
        if precision {
            presented();
            // Hit the floating Capture button, not the selection surface.
            p.send_pointer(PointerInput::move_to(278., 394.));
            p.send_pointer(PointerInput::down(278., 394., PointerButton::Primary));
            p.send_pointer(PointerInput::up(278., 394., PointerButton::Primary));
        }
    }
    let picked = rx.recv().unwrap_or(Ok(None));
    let (hidden, ready) = mpsc::channel();
    for panel in &panels {
        let hidden = hidden.clone();
        panel.hide();
        panel.after_hidden(move |_, _| {
            let _ = hidden.send(());
        });
    }
    drop(hidden);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let mut removed = true;
    for _ in &panels {
        removed &= ready
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .is_ok();
    }
    for panel in panels {
        panel.close();
    }
    if !removed && matches!(picked, Ok(Some(_))) {
        return Err("Couldn’t hide the selection. Please try again.".into());
    }
    picked
}

// Exercise native show, drag and hide without touching Screen Recording or the clipboard.
#[cfg(debug_assertions)]
pub fn check_picker(app: rune::App<State>) {
    let app = app.windowless().accessory().keep_running();
    let owner = app.handle();
    app.handle().update(move |s, _| {
        let displays = screens();
        let frozen = vec![s.sample.source.clone(); displays.len()];
        std::thread::spawn(move || {
            for precision in [false, true] {
                let result = pick(&owner, &displays, &frozen, precision);
                eprintln!("Picker smoke result {result:?}");
                if !matches!(
                    result,
                    Ok(Some(Area {
                        frame: Frame {
                            x: 140,
                            y: 200,
                            w: 240,
                            h: 160
                        },
                        ..
                    }))
                ) {
                    std::process::exit(1);
                }
            }
            owner.quit();
        });
    });
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        eprintln!("Picker did not finish in time");
        std::process::exit(1);
    });
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[tear_pbt::test(runs = 80)]
    fn moving_displays_changes_global_coordinates_but_not_local_pixels(
        origin: (i16, i16),
        start: [u8; 2],
        extent: [u8; 2],
        retina: bool,
    ) {
        let scale = if retina { 2 } else { 1 };
        let moved = Screen {
            origin: (origin.0.into(), origin.1.into()),
            size: (48, 32),
            scale: scale as f32,
            ..screen()
        };
        let x = u32::from(start[0]) % 48;
        let y = u32::from(start[1]) % 32;
        let frame = Frame {
            x,
            y,
            w: 1 + u32::from(extent[0]) % (48 - x),
            h: 1 + u32::from(extent[1]) % (32 - y),
        };
        let area = Area {
            screen: screen(),
            frame,
        }
        .resolve(&[moved])
        .unwrap();
        assert_eq!(
            area.flag(),
            format!(
                "-R{},{},{},{}",
                moved.origin.0 + x as i32,
                moved.origin.1 + y as i32,
                frame.w,
                frame.h
            )
        );
        let image = image::RgbaImage::from_fn(48 * scale, 32 * scale, |x, y| {
            image::Rgba([x as u8, y as u8, 0, 255])
        });
        let pixels = rune::Pixels::new();
        pixels.set(image.width(), image.height(), image.into_raw());
        let out = area.extract(&pixels).unwrap();
        assert_eq!(out.dimensions(), (frame.w * scale, frame.h * scale));
        for (i, j, p) in out.enumerate_pixels() {
            assert_eq!(p.0, [(x * scale + i) as u8, (y * scale + j) as u8, 0, 255]);
        }
        let smaller = Screen {
            size: (frame.right() - 1, 32),
            ..moved
        };
        assert!(area.resolve(&[smaller]).is_none());
    }

    fn screen() -> Screen {
        Screen {
            id: NativeDisplayId::MacOS(42),
            origin: (-960, -120),
            size: (960, 600),
            scale: 2.,
        }
    }

    #[test]
    fn loupe_flips_away_from_edges_and_selection() {
        for p in [[959., 10.], [960., 600.], [10., 590.], [450., 300.]] {
            let [x, y] = loupe_position(p, [960., 600.]);
            assert!(x >= 0. && y >= 0. && x + 90. <= 960. && y + 90. <= 600.);
            assert!(x > p[0] || x + 90. < p[0]);
        }
    }
    #[test]
    fn frozen_crop_is_local_retina_and_contains_only_the_selection() {
        let src = rune::Pixels::new();
        let image =
            image::RgbaImage::from_fn(1920, 1200, |x, y| image::Rgba([x as u8, y as u8, 1, 255]));
        src.set(1920, 1200, image.into_raw());
        let shot = Area {
            screen: screen(),
            frame: Frame {
                x: 10,
                y: 15,
                w: 23,
                h: 35,
            },
        }
        .crop(&src, "Area")
        .unwrap();
        assert_eq!(shot.doc.source.size(), (46, 70));
        let out = image::load_from_memory(&shot.png).unwrap().to_rgba8();
        assert_eq!(out.get_pixel(0, 0).0, [20, 30, 1, 255]);
        assert_eq!(out.get_pixel(45, 69).0, [65, 99, 1, 255]);
        assert!(!shot.doc.can_undo());
    }
    #[test]
    fn quick_drag_releases_in_global_points_and_tracks_the_display() {
        let (tx, rx) = mpsc::channel();
        let mut rt = Runtime::new(
            Picker::new(screen(), false, tx),
            view,
            (960., 600.),
            Env::default(),
        );
        rt.frame(0.);
        rt.pointer_move(312., 210.);
        rt.pointer_down(312., 210.);
        rt.frame(0.01);
        rt.pointer_move(12., 10.);
        rt.frame(0.01);
        assert!(rx.try_recv().is_err());
        rt.pointer_up(12., 10.);
        rt.frame(0.01);
        let area = rx.try_recv().unwrap().unwrap().unwrap();
        assert_eq!(area.flag(), "-R-948,-110,300,200");
        assert_eq!(area.resolve(&[]), None);
        assert_eq!(
            area.resolve(&[Screen {
                size: (200, 100),
                ..screen()
            }]),
            None
        );
        let moved = Screen {
            origin: (200, 100),
            ..screen()
        };
        assert_eq!(area.resolve(&[moved]).unwrap().flag(), "-R212,110,300,200");
    }

    fn precision() -> (Runtime<Picker>, mpsc::Receiver<Pick>) {
        let (tx, rx) = mpsc::channel();
        let mut rt = Runtime::new(
            Picker::new(screen(), true, tx),
            view,
            (960., 600.),
            Env::default(),
        );
        rt.on_key = Some(Picker::key);
        rt.frame(0.);
        (rt, rx)
    }

    fn key(rt: &mut Runtime<Picker>, key: Key, shift: bool) {
        rt.key(rune::KeyEvent {
            key,
            mods: rune::Mods {
                shift,
                ..Default::default()
            },
        });
        rt.frame(0.02);
    }

    #[test]
    fn precision_waits_for_confirm_and_supports_drag_resize_nudge_and_clamping() {
        let (mut rt, rx) = precision();
        crate::tests::gesture(&mut rt, (100., 120.), (300., 200.));
        assert!(rt.find("confirm-area").is_some());
        crate::tests::gesture(&mut rt, (200., 200.), (-20., 25.));
        crate::tests::gesture(&mut rt, (380., 345.), (30., 25.));
        key(&mut rt, Key::Left, false);
        key(&mut rt, Key::Down, true);
        let frame = Frame {
            x: 79,
            y: 155,
            w: 330,
            h: 225,
        };
        assert_eq!(rt.state.rect, Some(frame));
        assert!(rx.try_recv().is_err());
        crate::tests::gesture(&mut rt, (150., 180.), (-136., -166.));
        assert_eq!(
            rt.state.rect,
            Some(Frame {
                x: 0,
                y: 0,
                ..frame
            })
        );
        assert!(rx.try_recv().is_err());
        key(&mut rt, Key::Enter, false);
        assert_eq!(
            rx.try_recv().unwrap().unwrap().unwrap().flag(),
            "-R-960,-120,330,225"
        );
    }

    #[test]
    fn precision_buttons_and_escape_finish_only_the_current_selection() {
        for action in ["confirm-area", "cancel-area", "escape"] {
            let (mut rt, rx) = precision();
            crate::tests::gesture(&mut rt, (50., 50.), (180., 100.));
            crate::tests::gesture(&mut rt, (952., 588.), (-220., -180.));
            assert!(rx.try_recv().is_err());
            if action == "escape" {
                key(&mut rt, Key::Escape, false)
            } else {
                crate::tests::click(&mut rt, action)
            }
            let area = rx.try_recv().unwrap().unwrap();
            assert_eq!(
                area.map(|a| a.frame),
                (action == "confirm-area").then_some(Frame {
                    x: 732,
                    y: 408,
                    w: 220,
                    h: 180
                })
            );
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    #[ignore = "requires Metal and renders a simulated selection on the bundled sample"]
    fn render_adjustable_capture() {
        let spec = rune::AppSpec::new(
            "Adjustable capture",
            (800., 500.),
            || {
                let mut s = Picker::new(screen(), true, mpsc::channel().0);
                s.rect = Some(Frame {
                    x: 180,
                    y: 96,
                    w: 440,
                    h: 270,
                });
                (s, State::new().sample.source)
            },
            |(s, image), cx| {
                let (w, h) = cx.window_size();
                el().size(w, h)
                    .pixels_fit(image, rune::SurfaceFit::Fill)
                    .child(picker(s, w, h))
            },
        );
        rune::App::new(spec)
            .args(["--snap", "target/adjustable.png", "--scale", "1"].map(String::from))
            .run();
    }
}
