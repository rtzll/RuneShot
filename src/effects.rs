//! Region effects share their geometry between the live canvas and flattened exports.
use crate::document::{Document, Frame, Mark, Tool};
use image::{Rgba, RgbaImage};

pub const DIM: u8 = 116;

impl Frame {
    pub fn right(self) -> u32 {
        self.x + self.w
    }
    pub fn bottom(self) -> u32 {
        self.y + self.h
    }

    pub fn intersection(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let w = self.right().min(other.right()).saturating_sub(x);
        let h = self.bottom().min(other.bottom()).saturating_sub(y);
        (w > 0 && h > 0).then_some(Self { x, y, w, h })
    }
}

// Split at each horizontal edge, then omit the union of the lit intervals in that band.
// No double-darkening when two spotlights overlap.
pub fn shade<'a>(frame: Frame, marks: impl Iterator<Item = &'a Mark>) -> Vec<Frame> {
    let spots: Vec<_> = marks
        .filter(|m| m.tool == Tool::Spotlight && m.valid())
        .filter_map(|m| m.bounds().intersection(frame))
        .collect();
    if spots.is_empty() {
        return vec![];
    }
    let mut edges = vec![frame.y, frame.bottom()];
    for r in &spots {
        edges.extend([r.y, r.bottom()]);
    }
    edges.sort_unstable();
    edges.dedup();
    let mut shaded = vec![];
    let mut spans = vec![];
    for pair in edges.windows(2) {
        let y = pair[0];
        let h = pair[1] - y;
        spans.clear();
        spans.extend(
            spots
                .iter()
                .filter(|r| r.y <= y && y < r.bottom())
                .map(|r| (r.x, r.right())),
        );
        spans.sort_unstable();
        let mut x = frame.x;
        for &(left, right) in &spans {
            if left > x {
                shaded.push(Frame {
                    x,
                    y,
                    w: left - x,
                    h,
                });
            }
            x = x.max(right);
        }
        if x < frame.right() {
            shaded.push(Frame {
                x,
                y,
                w: frame.right() - x,
                h,
            });
        }
    }
    shaded
}

pub fn redactions<'a>(marks: impl Iterator<Item = &'a Mark>) -> Vec<Frame> {
    marks
        .filter(|m| m.tool == Tool::Redact && m.valid())
        .map(Mark::bounds)
        .collect()
}

impl Document {
    // One texel per block. Bound the number of source samples per block even for large
    // Retina captures so dragging a region doesn't require rasterizing the entire page.
    pub fn mosaic(&self, mark: &Mark, frame: Frame, masks: &[Frame]) -> Option<(Frame, RgbaImage)> {
        if mark.tool != Tool::Pixelate || !mark.valid() {
            return None;
        }
        let area = mark.bounds().intersection(frame)?;
        let block = mark.width.round().max(8.) as u32;
        let cols = (area.w / block).max(1);
        let rows = (area.h / block).max(1);
        let grid = self.source.with_rgba(|stride, _, pixels| {
            RgbaImage::from_fn(cols, rows, |col, row| {
                let x0 = area.x + col * area.w / cols;
                let x1 = area.x + (col + 1) * area.w / cols;
                let y0 = area.y + row * area.h / rows;
                let y1 = area.y + (row + 1) * area.h / rows;
                let mut sums = [0u32; 3];
                let mut count = 0;
                for y in (y0..y1).step_by((y1 - y0).div_ceil(8) as usize) {
                    for x in (x0..x1).step_by((x1 - x0).div_ceil(8) as usize) {
                        // Never let a covered pixel contribute to a neighbouring block's colour.
                        count += 1;
                        if masks
                            .iter()
                            .any(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
                        {
                            continue;
                        }
                        let i = ((y * stride + x) * 4) as usize;
                        for c in 0..3 {
                            sums[c] += pixels[i + c] as u32 * pixels[i + 3] as u32 / 255;
                        }
                    }
                }
                let [r, g, b] = sums.map(|v| (v / count) as u8);
                Rgba([r, g, b, 255])
            })
        })?;
        Some((area, grid))
    }

    pub fn pixelate(&self, out: &mut RgbaImage, frame: Frame) {
        let masks = redactions(self.edits.iter());
        for (area, grid) in self
            .edits
            .iter()
            .filter_map(|m| self.mosaic(m, frame, &masks))
        {
            for y in 0..area.h {
                let row = (2 * y + 1) * grid.height() / (2 * area.h);
                for x in 0..area.w {
                    let col = (2 * x + 1) * grid.width() / (2 * area.w);
                    out[(area.x - frame.x + x, area.y - frame.y + y)] = grid[(col, row)];
                }
            }
        }
    }

    pub fn dim(&self, out: &mut RgbaImage, frame: Frame) {
        for area in shade(frame, self.edits.iter()) {
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    let pixel = &mut out[(x - frame.x, y - frame.y)];
                    for c in &mut pixel.0[..3] {
                        *c = ((*c as u16 * (255 - DIM) as u16 + 127) / 255) as u8;
                    }
                }
            }
        }
    }
}
