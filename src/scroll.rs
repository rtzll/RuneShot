//! User-driven scrolling. Register consecutive frames using bands of samples
//! and reject ambiguous matches rather than guessing how much to append.
use crate::{Document, Job, State, area, capture::Shot, ui};
use image::RgbaImage;
use rune::{Align, Color, DisplayTarget, OverlayHandle, OverlayOptions, OverlaySpec, ScreenEdge};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

fn difference(a: &RgbaImage, b: &RgbaImage, y: u32, z: u32) -> u32 {
    let n = 64.min(a.width());
    let mut error = 0;
    for i in 0..n {
        let x = (i * a.width() + a.width() / 2) / n;
        let p = a.get_pixel(x, y);
        let q = b.get_pixel(x, z);
        error += (0..3).map(|c| p[c].abs_diff(q[c]) as u32).sum::<u32>();
    }
    error / (n * 3)
}
fn displacement(a: &RgbaImage, b: &RgbaImage) -> Option<(u32, u32)> {
    if a.dimensions() != b.dimensions() || a.width() < 16 || a.height() < 48 {
        return None;
    }
    let h = a.height();
    let changed = |y: &u32| difference(a, b, *y, *y) > 2;
    let Some(top) = (0..h).find(changed) else {
        return Some((0, 0));
    };
    let bottom = (0..h).rfind(changed)? + 1;
    if bottom - top < 20 {
        return None;
    }
    let mut best = (u32::MAX, 0);
    let mut second = u32::MAX;
    for shift in 1..=(bottom - top) * 3 / 4 {
        let overlap = bottom - top - shift;
        let mut err = 0;
        for i in 0..48 {
            let y = top + i * overlap / 48;
            err += difference(a, b, y + shift, y).min(60);
            if err > second {
                break;
            }
        }
        if err < best.0 {
            second = best.0;
            best = (err, shift)
        } else {
            second = second.min(err)
        }
    }
    if best.0 > 48 * 5 || second <= best.0 + 12 {
        return None;
    }
    let shift = best.1;
    // Keep repeated header/footer chrome only once. Move the seam into
    // matched content to allow for plain rows at both edges.
    let seam = top + (bottom - top - shift) / 2;
    Some((shift, seam))
}
struct Stitch {
    last: RgbaImage,
    output: RgbaImage,
}
impl Stitch {
    fn new(image: RgbaImage) -> Self {
        Self {
            last: image.clone(),
            output: image,
        }
    }
    fn append(&mut self, frame: RgbaImage) -> Result<bool, String> {
        let Some((dy, seam)) = displacement(&self.last, &frame) else {
            return Ok(false);
        };
        if dy == 0 {
            return Ok(true);
        }
        let (w, h) = self.output.dimensions();
        if h + dy > 8192 {
            return Err("Reached the 8192 px limit".into());
        }
        let y = h - self.last.height() + seam + dy;
        let stride = w as usize * 4;
        let mut bytes = std::mem::take(&mut self.output).into_raw();
        bytes.truncate(y as usize * stride);
        bytes.extend_from_slice(&frame.as_raw()[seam as usize * stride..]);
        self.output =
            RgbaImage::from_raw(w, h + dy, bytes).expect("matched widths and bounded height");
        self.last = frame;
        Ok(true)
    }
}
enum End {
    Finish,
    Cancel,
}
struct Bar {
    message: String,
    stop: Sender<End>,
}
pub struct Session {
    panel: OverlayHandle<Bar>,
    stop: Sender<End>,
}
fn bar(s: &Bar, _: &mut rune::Cx<Bar>) -> rune::El {
    rune::row()
        .size(360., 38.)
        .center()
        .gap(6.)
        .radius(12.)
        .fill(crate::document::color(ui::DARK).alpha(0.96))
        .child(
            rune::text(&s.message)
                .font(rune::TextStyle::new(12., 520.))
                .color(Color::WHITE)
                .w(222.)
                .truncate(),
        )
        .child(
            ui::button("cancel-scroll", "Cancel")
                .size(30., 28.)
                .child(rune::icon(&crate::icons::CLOSE, 16.).color(Color::WHITE))
                .on_press(|s: &mut Bar| {
                    let _ = s.stop.send(End::Cancel);
                }),
        )
        .child(
            ui::button("finish-scroll", "Done")
                .size(74., 28.)
                .fill(crate::document::color(ui::ACCENT))
                .child(rune::text("Done").color(Color::BLACK))
                .on_press(|s: &mut Bar| {
                    let _ = s.stop.send(End::Finish);
                }),
        )
}
fn record(
    area: area::Area,
    first: RgbaImage,
    panel: &OverlayHandle<Bar>,
    rx: Receiver<End>,
) -> Result<Option<Shot>, String> {
    let mut stitch = Stitch::new(first);
    let start = Instant::now();
    panel.show();
    loop {
        let action = rx.recv_timeout(Duration::from_millis(240));
        match action {
            Ok(End::Cancel) | Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
            Ok(End::Finish) => break,
            _ if start.elapsed() > Duration::from_secs(90) => break,
            _ => {}
        }
        let result = stitch.append(area.sample()?);
        let height = stitch.output.height();
        let message = match result {
            Ok(true) => format!("Scroll down slowly   ·   {height} px"),
            Ok(false) => "No match · Scroll back a little".into(),
            Err(_) => "Image full · Click Done".into(),
        };
        panel.update(move |s, _| s.message = message);
    }
    let png = Document::encode_png(&stitch.output)?;
    Ok(Some(Shot {
        doc: Document::from_image(stitch.output, "Scrolling"),
        png,
    }))
}
impl State {
    pub fn scroll_capture(&mut self) {
        if let Some(session) = &self.scrolling {
            let _ = session.stop.send(End::Finish);
            return;
        }
        if self.busy.is_some() {
            return;
        }
        let Some(app) = self.app.clone() else { return };
        let displays = area::screens();
        let (stop, rx) = mpsc::channel();
        let control = stop.clone();
        let panel = app.overlay(move || {
            let spec = OverlaySpec {
                name: "Scrolling capture",
                size: (360., 38.),
                edge: ScreenEdge::Top,
                margin: 44.,
                align: Align::Center,
                inset: 0.,
                interactive: true,
                view: bar,
            }
            .options(OverlayOptions {
                exclude_from_capture: true,
                display: DisplayTarget::UnderPointer,
                ..Default::default()
            });
            (
                spec,
                Bar {
                    message: "Scroll down slowly".into(),
                    stop: control,
                },
            )
        });
        self.scrolling = Some(Session {
            panel: panel.clone(),
            stop,
        });
        self.busy = Some(Job::Capture);
        self.pins.hide();
        self.update_visibility();
        app.hide();
        if let Some(settings) = &self.settings {
            settings.hide()
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(160));
            let result = (|| {
                let frozen = area::freeze(&displays)?;
                let Some(region) = area::pick(&app, &displays, &frozen, false)? else {
                    return Ok(None);
                };
                let first = region.sample()?;
                drop(frozen);
                if first.height() < 48 || first.width() < 16 {
                    return Err("Select a larger region for scrolling.".into());
                }
                record(region, first, &panel, rx)
            })();
            app.update(move |s, _| {
                if let Some(session) = s.scrolling.take() {
                    session.panel.close()
                }
                s.pins.restore();
                s.busy = None;
                match result {
                    Ok(Some(shot)) => s.captured(shot),
                    Ok(None) => {}
                    Err(e) => {
                        s.status = e;
                        if let Some(app) = &s.app {
                            app.open()
                        }
                    }
                }
                s.update_visibility()
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn frame(dy: u32) -> RgbaImage {
        RgbaImage::from_fn(160, 240, |x, y| {
            let y = if (20..225).contains(&y) { y + dy } else { y };
            image::Rgba([
                ((x * 13 + y * 79) % 251) as u8,
                ((y * y + 17 * x) % 239) as u8,
                21,
                255,
            ])
        })
    }
    #[test]
    fn stitches_overlaps_without_repeating_sticky_bands() {
        let mut s = Stitch::new(frame(0));
        for offset in [0, 51, 116, 116] {
            assert!(s.append(frame(offset)).unwrap())
        }
        assert_eq!(s.output.height(), 356);
        for y in 0..356 {
            let expected = if y < 225 {
                *frame(0).get_pixel(7, y)
            } else {
                *frame(116).get_pixel(7, y - 116)
            };
            assert_eq!(*s.output.get_pixel(7, y), expected);
        }
    }
    #[test]
    fn incompatible_frames_do_not_mutate_the_output() {
        let mut s = Stitch::new(frame(0));
        assert!(!s.append(frame(192)).unwrap());
        assert_eq!(s.output, frame(0));
    }
}
