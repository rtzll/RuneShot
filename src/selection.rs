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
    pub guides: [Option<f32>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    if mark.tool == crate::Tool::Arrow {
        let [[left, top], _, [right, bottom], _] = frame.corners();
        let [a, b] = [mark.points[0], mark.points[1]];
        for (i, p) in next.points.iter_mut().enumerate() {
            if let Some(end) = corner {
                if i == end {
                    p[0] = (p[0] + delta[0]).clamp(left, right);
                    p[1] = (p[1] + delta[1]).clamp(top, bottom)
                }
            } else {
                for (j, (lo, hi)) in [(left, right), (top, bottom)].into_iter().enumerate() {
                    let min = lo - a[j].min(b[j]);
                    let max = hi - a[j].max(b[j]);
                    if min <= max {
                        p[j] += delta[j].clamp(min, max)
                    }
                }
            }
        }
        return next;
    }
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
            if m.tool == crate::Tool::Arrow {
                return arrow_hit(m, i, point, scale);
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
        self.backdrop = None;
        self.compare = None;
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
                guides: [None; 2],
            };
        }
        let Some(hit) = self.selection.adjusting else {
            return false;
        };
        let delta = [(d.dx / scale).round(), (d.dy / scale).round()];
        let mut next = adjusted(&self.current().edits[hit.index], frame, hit.corner, delta);
        self.selection.guides = [None; 2];
        if delta != [0., 0.]
            && hit.corner.is_none()
            && !tx.mods().ctrl
            && !matches!(next.tool, crate::Tool::Redact | crate::Tool::Arrow)
        {
            let (shift, guides) = snap(&next, hit.index, &self.current().edits, scale, frame);
            next = adjusted(&next, frame, None, shift);
            if d.phase != Phase::Up {
                self.selection.guides = guides;
            }
        }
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

fn snap(
    m: &Mark,
    index: usize,
    others: &[Mark],
    scale: f32,
    frame: Frame,
) -> (Point, [Option<f32>; 2]) {
    let anchors = |r: Frame| {
        let [[x, y], _, [u, v], _] = r.corners();
        [[x, (x + u) / 2., u], [y, (y + v) / 2., v]]
    };
    let from = anchors(m.bounds());
    let mut shift = [0.; 2];
    let mut guides = [None; 2];
    for (i, other) in others.iter().enumerate() {
        if i == index || !other.tool.region() {
            continue;
        }
        let Some(bounds) = other.bounds().intersection(frame) else {
            continue;
        };
        let to = anchors(bounds);
        for axis in 0..2 {
            for a in from[axis] {
                for b in to[axis] {
                    let delta = b - a;
                    if delta.abs() * scale <= 4.
                        && delta.fract() == 0.
                        && (guides[axis].is_none() || delta.abs() < f32::abs(shift[axis]))
                    {
                        shift[axis] = delta;
                        guides[axis] = Some(b);
                    }
                }
            }
        }
    }
    (shift, guides)
}

fn arrow_hit(m: &Mark, index: usize, [x, y]: Point, scale: f32) -> Option<Hit> {
    let [a, b] = [m.points[0], m.points[1]];
    let dist = |p: Point| (p[0] - x).hypot(p[1] - y) * scale;
    let end = usize::from(dist(b) < dist(a));
    if dist(m.points[end]) <= 8. {
        return Some(Hit {
            index,
            corner: Some(end),
        });
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (dist([a[0] + dx * t, a[1] + dy * t]) <= 5. + m.width * scale / 2.).then_some(Hit {
        index,
        corner: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 120)]
    fn moves_and_corner_drags_stay_inside_the_crop(
        offset: [u8; 2],
        extent: [u8; 2],
        delta: [i16; 2],
        handle: Option<u8>,
    ) {
        let frame = Frame {
            x: 43,
            y: 19,
            w: 260,
            h: 260,
        };
        let x = u32::from(offset[0]);
        let y = u32::from(offset[1]);
        let r = Frame {
            x: frame.x + x,
            y: frame.y + y,
            w: 1 + u32::from(extent[0]) % (frame.w - x),
            h: 1 + u32::from(extent[1]) % (frame.h - y),
        };
        let corner = handle.map(|i| usize::from(i % 4));
        let next = r.adjusted(frame, corner, delta.map(f32::from));
        assert_eq!(next.intersection(frame), Some(next));
        if let Some(i) = corner {
            let opposite = (i + 2) % 4;
            assert_eq!(next.corners()[opposite], r.corners()[opposite]);
        } else {
            assert_eq!((next.w, next.h), (r.w, r.h));
        }
        let center = [
            next.x as f32 + next.w as f32 / 2.,
            next.y as f32 + next.h as f32 / 2.,
        ];
        assert_eq!(
            next.hit(3, center, 0.5),
            Some(Hit {
                index: 3,
                corner: None
            })
        );
    }

    #[test]
    fn snap_uses_screen_distance_and_ignores_self() {
        let mut m = Mark::start(crate::Tool::Box, 0, 1., [12., 18.]);
        m.extend([32., 38.]);
        let mut other = m.clone();
        other.points = vec![[10., 60.], [30., 80.]];
        let f = Frame {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        };
        let marks = [m.clone(), other];
        assert_eq!(snap(&m, 0, &marks, 1., f).0, [-2., 0.]);
        assert_eq!(snap(&m, 0, &marks, 3., f).1, [None, None]);
    }
    #[test]
    fn arrow_ends_preserve_direction_and_horizontal_lines_move() {
        let mut m = Mark::start(crate::Tool::Arrow, 0, 2., [80., 40.]);
        m.extend([10., 40.]);
        let f = Frame {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        };
        assert_eq!(arrow_hit(&m, 1, [11., 41.], 1.).unwrap().corner, Some(1));
        assert_eq!(arrow_hit(&m, 1, [40., 40.], 1.).unwrap().corner, None);
        assert!(arrow_hit(&m, 1, [40., 20.], 1.).is_none());
        let next = adjusted(&m, f, Some(1), [20., -100.]);
        assert_eq!(next.points, [[80., 40.], [30., 0.]]);
        assert_eq!(
            adjusted(&m, f, None, [-40., 20.]).points,
            [[70., 60.], [0., 60.]]
        );
    }
}
