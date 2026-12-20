//! Hit testing and direct manipulation use the same source-pixel bounds as the export.
use crate::{
    State,
    document::{Frame, Mark, Point},
};
use rune::{Cursor, Drag, Phase, PointerEvent, Tx};

#[derive(Default)]
pub struct Selection {
    pub active: Option<usize>,
    pub hover: Option<Hit>,
    pub adjusting: Option<Hit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub index: usize,
    pub corner: Option<usize>,
}

impl Selection {
    pub fn cursor(&self) -> Cursor {
        match self.adjusting.or(self.hover).map(|h| h.corner) {
            Some(Some(0 | 2)) => Cursor::ResizeNwse,
            Some(Some(_)) => Cursor::ResizeNesw,
            Some(None) if self.adjusting.is_some() => Cursor::Grabbing,
            Some(None) => Cursor::Grab,
            None => Cursor::Crosshair,
        }
    }
}

impl Frame {
    pub fn corners(self) -> [Point; 4] {
        let (l, t, r, b) = (
            self.x as f32,
            self.y as f32,
            self.right() as f32,
            self.bottom() as f32,
        );
        [[l, t], [r, t], [r, b], [l, b]]
    }

    pub fn hit(self, index: usize, [x, y]: Point, scale: f32) -> Option<Hit> {
        let [[l, t], _, [r, b], _] = self.corners();
        let inside = x >= l && x <= r && y >= t && y <= b;
        // Leave the middle of even a thin highlight available as a move target.
        let reach = if inside {
            8f32.min(self.w.max(self.h) as f32 * scale * 0.3)
        } else {
            8.
        };
        let corner = self
            .corners()
            .into_iter()
            .enumerate()
            .map(|(i, [a, b])| (i, (a - x).hypot(b - y) * scale))
            .filter(|&(_, dist)| dist <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        (inside || corner.is_some()).then_some(Hit { index, corner })
    }

    // Shared by the editor (source pixels) and the screen picker (display points).
    pub fn adjusted(self, frame: Frame, corner: Option<usize>, [dx, dy]: Point) -> Frame {
        let [[l, t], _, [r, b], _] = self.corners();
        let [[left, top], _, [right, bottom], _] = frame.corners();
        let axis = |a: f32, b: f32, lo: f32, hi: f32, delta: f32, first: bool| {
            if corner.is_none() {
                let d = delta.clamp(lo - a, hi - b);
                (a + d, b + d)
            } else if first {
                ((a + delta).clamp(lo, b - 1.), b)
            } else {
                (a, (b + delta).clamp(a + 1., hi))
            }
        };
        let (x0, x1) = axis(l, r, left, right, dx, matches!(corner, Some(0 | 3)));
        let (y0, y1) = axis(t, b, top, bottom, dy, matches!(corner, Some(0 | 1)));
        Frame::between([x0, y0], [x1, y1])
    }
}

fn adjusted(mark: &Mark, frame: Frame, corner: Option<usize>, delta: Point) -> Mark {
    let mut next = mark.clone();
    let Some(bounds) = mark.bounds().intersection(frame) else {
        return next;
    };
    let result = bounds.adjusted(frame, corner, delta);
    if result != bounds {
        let [a, _, b, _] = result.corners();
        next.points = vec![a, b];
    }
    next
}

impl State {
    fn hit_region(&self, point: Point, scale: f32, option: bool) -> Option<Hit> {
        if option || !self.tool.region() {
            return None;
        }
        let doc = self.current();
        let frame = doc.frame();
        let hit = |i: usize| {
            let m = doc.edits.get(i)?;
            if !m.tool.region() {
                return None;
            }
            let mut hit = m.bounds().intersection(frame)?.hit(i, point, scale)?;
            if m.label.is_some() {
                hit.corner = None;
            }
            Some(hit)
        };
        // A visible corner stays grabbable through an overlapping rectangle.
        self.selection
            .active
            .and_then(hit)
            .filter(|h| h.corner.is_some())
            .or_else(|| (0..doc.edits.len()).rev().find_map(hit))
    }

    pub fn hover_region(&mut self, p: PointerEvent, tx: &mut Tx) {
        if p.pressing || self.pending.is_some() || self.home {
            return;
        }
        let frame = self.current().frame();
        let hit = self.hit_region(
            frame.at(p.x, p.y, p.w, p.h),
            p.w / frame.w as f32,
            tx.mods().alt,
        );
        if self.selection.hover == hit {
            tx.live_only();
        } else {
            self.selection.hover = hit;
        }
    }

    pub fn visible_marks(&self) -> impl Iterator<Item = &Mark> {
        let slot = self.selection.adjusting.map(|h| h.index);
        self.current()
            .edits
            .iter()
            .enumerate()
            .map(move |(i, m)| {
                if slot == Some(i) {
                    self.pending.as_ref().unwrap_or(m)
                } else {
                    m
                }
            })
            .chain(self.pending.iter().filter(move |_| slot.is_none()))
    }

    pub fn clear_selection(&mut self) {
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.reading = None;
        self.draft = None;
        self.pending = None;
        self.selection = Selection::default();
    }

    pub fn remove_selection(&mut self) {
        if let Some(i) = self.selection.active {
            self.modify(|doc| doc.remove(i));
            self.clear_selection();
        }
    }

    pub fn nudge(&mut self, by: Point) {
        if let Some(i) = self.selection.active {
            let doc = self.current();
            let mark = adjusted(&doc.edits[i], doc.frame(), None, by);
            self.modify(|doc| doc.replace(i, mark));
            self.selection.hover = None;
        }
    }

    // Keep the committed mark intact during a gesture. A cancelled drag simply drops the preview.
    pub fn adjust_region(&mut self, d: &Drag, tx: &Tx) -> bool {
        let frame = self.current().frame();
        let scale = d.w / frame.w as f32;
        if d.phase == Phase::Down {
            let target = self.hit_region(frame.at(d.x, d.y, d.w, d.h), scale, tx.mods().alt);
            self.selection = Selection {
                active: target.map(|h| h.index),
                hover: target,
                adjusting: target,
            };
        }
        let Some(hit) = self.selection.adjusting else {
            return false;
        };
        let delta = [(d.dx / scale).round(), (d.dy / scale).round()];
        let next = adjusted(&self.current().edits[hit.index], frame, hit.corner, delta);
        if d.phase == Phase::Up {
            self.pending = None;
            self.selection.adjusting = None;
            self.modify(|doc| doc.replace(hit.index, next));
            self.selection.hover =
                self.hit_region(frame.at(d.x, d.y, d.w, d.h), scale, tx.mods().alt);
        } else {
            self.pending = Some(next);
        }
        true
    }
}
