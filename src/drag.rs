use crate::document::Document;
use rune::{DragImage, DragItem, Pixels, Tx};
use std::cell::Cell;
use std::collections::VecDeque;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};
use tempfile::TempDir;

#[derive(Default)]
pub struct Source {
    pub png: Vec<u8>,
    // Rune requests the payload through a shared reference at the drag threshold.
    file: Cell<Option<TempDir>>,
}

impl Source {
    pub fn item(&self, image: &Pixels, size: (f32, f32), radius: f32) -> Option<DragItem> {
        if self.png.is_empty() {
            return None;
        }
        let mut item = DragItem::new().png(&self.png[..]);
        // A single pasteboard item can be read as a file in Finder or as pixels in an editor.
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        builder.permissions(fs::Permissions::from_mode(0o700));
        if let Ok(dir) = builder.prefix("runeshot-drop-").tempdir() {
            let path = dir.path().join(Document::filename());
            if fs::write(&path, &self.png).is_ok() {
                item = item.file(path);
                self.file.set(Some(dir));
            }
        }
        if let Some(thumbnail) = thumbnail(image, size, radius) {
            item = item.image(thumbnail.over_element());
        }
        Some(item)
    }

    pub fn batch(
        &self,
        images: &[&Source],
        image: &Pixels,
        size: (f32, f32),
        radius: f32,
    ) -> Option<DragItem> {
        let dir = tempfile::Builder::new()
            .prefix("runeshot-drop-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .ok()?;
        let mut item = DragItem::new();
        let name = Document::filename();
        for (i, source) in images.iter().enumerate() {
            if source.png.is_empty() {
                return None;
            }
            let path = dir.path().join(format!("{:02} {name}", i + 1));
            fs::write(&path, &source.png).ok()?;
            item = item.file(path);
        }
        if let Some(thumbnail) = drag_picture(image, size, radius, images.len()) {
            item = item.image(thumbnail.over_element());
        }
        self.file.set(Some(dir));
        Some(item)
    }

    pub fn take_file(&self) -> Option<TempDir> {
        self.file.take()
    }
}

// Lift the image without the hover controls. Match the card's aspect fit, even for narrow crops.
fn thumbnail(image: &Pixels, size: (f32, f32), radius: f32) -> Option<DragImage> {
    drag_picture(image, size, radius, 1)
}
fn drag_picture(
    image: &Pixels,
    (width, height): (f32, f32),
    radius: f32,
    count: usize,
) -> Option<DragImage> {
    let (width, height) = ((width * 2.) as u32, (height * 2.) as u32);
    let radius = radius * 2.;
    let mut canvas = image::RgbaImage::new(width, height);
    image.with_rgba(|w, h, rgba| {
        let scale = (width as f32 / w as f32).min(height as f32 / h as f32);
        let dw = (w as f32 * scale).round().max(1.) as u32;
        let dh = (h as f32 * scale).round().max(1.) as u32;
        let src = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, rgba)?;
        let radius = radius.min(dw.min(dh) as f32 / 2.);
        // Sample only the small preview. A two-pass resize needs a full-width float buffer.
        let pixels = image::RgbaImage::from_fn(dw, dh, |x, y| {
            let u = (x as f32 + 0.5) / dw as f32;
            let v = (y as f32 + 0.5) / dh as f32;
            let mut pixel =
                image::imageops::sample_bilinear(&src, u, v).unwrap_or(image::Rgba([0; 4]));
            let dx = (radius - x.min(dw - 1 - x) as f32 - 0.5).max(0.);
            let dy = (radius - y.min(dh - 1 - y) as f32 - 0.5).max(0.);
            if dx > 0. && dy > 0. {
                let coverage = (radius + 0.5 - dx.hypot(dy)).clamp(0., 1.);
                pixel[3] = (pixel[3] as f32 * coverage).round() as u8;
            }
            pixel
        });
        image::imageops::replace(
            &mut canvas,
            &pixels,
            ((width - dw) / 2).into(),
            ((height - dh) / 2).into(),
        );
        if count > 1
            && let Some(label) =
                crate::label::Label::new(count.to_string(), 46, crate::ui::ACCENT, true, true)
        {
            label.overlay(&mut canvas, i64::from(width) - 57, 11);
        }
        DragImage::rgba(width, height, &canvas)
    })?
}

// Some destinations open the file asynchronously, after reporting a successful drop.
const GRACE: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct DroppedFiles(VecDeque<(Instant, TempDir)>);

impl DroppedFiles {
    pub fn retain(&mut self, dir: TempDir, tx: &mut Tx) {
        self.0.push_back((Instant::now() + GRACE, dir));
        tx.wake_after(GRACE);
    }

    pub fn poll(&mut self, now: Instant, tx: &mut Tx) {
        while let Some((until, _)) = self.0.front() {
            if *until > now {
                tx.wake_after(*until - now);
                break;
            }
            self.0.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_picture_rounds_the_image_without_stretching_thin_crops() {
        let image = Pixels::new();
        image.set(400, 40, [255, 125, 0, 255].repeat(400 * 40));
        let visual = thumbnail(&image, (200., 82.), 12.).unwrap();
        let pixels = image::load_from_memory(visual.png_data())
            .unwrap()
            .into_rgba8();
        assert_eq!(pixels.dimensions(), (400, 164));
        assert_eq!(pixels[(200, 61)][3], 0);
        assert_eq!(pixels[(200, 62)].0, [255, 125, 0, 255]);
        assert_eq!(pixels[(0, 62)][3], 0);
        assert_eq!(pixels[(1, 82)][3], 255);
        assert_eq!(pixels[(200, 102)][3], 0);
    }
}
