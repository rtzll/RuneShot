//! Keep camera motion separate from source-pixel annotations.
use crate::document::Point;
use std::time::{Duration, Instant};
#[derive(Clone, Copy)]
pub struct Geometry {
    pub size: Point,
    pub paper: Point,
    pub actual: f32,
}
pub struct Viewport {
    pub zoom: f32,
    offset: Point,
    pub indicator: bool,
    until: Option<Instant>,
}
impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1.,
            offset: [0.; 2],
            indicator: false,
            until: None,
        }
    }
}
impl Viewport {
    pub fn origin(&self, g: Geometry) -> Point {
        std::array::from_fn(|i| {
            let gap = (g.size[i] - g.paper[i] * self.zoom) / 2.;
            if gap >= 0. {
                gap
            } else {
                (gap + self.offset[i]).clamp(2. * gap, 0.)
            }
        })
    }
    fn place(&mut self, g: Geometry, origin: Point) {
        for (i, p) in origin.into_iter().enumerate() {
            let half = (g.paper[i] * self.zoom - g.size[i]) / 2.;
            self.offset[i] = if half <= 0. {
                0.
            } else {
                (p + half).clamp(-half, half)
            };
        }
    }
    pub fn pan(&mut self, g: Geometry, delta: Point) -> bool {
        let [x, y] = self.origin(g);
        self.place(g, [x + delta[0], y + delta[1]]);
        self.zoom > 1.
    }
    fn zoom_to(&mut self, g: Geometry, p: Point, target: f32) {
        let zoom = target.clamp(g.actual.min(1.), (g.actual * 12.).max(8.));
        let old = self.origin(g);
        let origin = std::array::from_fn(|i| p[i] - (p[i] - old[i]) * zoom / self.zoom);
        self.zoom = zoom;
        self.place(g, origin)
    }
    pub fn magnify(&mut self, g: Geometry, p: Point, target: f32, tx: &mut rune::Tx) {
        self.zoom_to(g, p, target);
        self.indicator = true;
        let delay = Duration::from_millis(850);
        self.until = Some(Instant::now() + delay);
        tx.wake_after(delay)
    }
    pub fn poll(&mut self, tx: &mut rune::Tx) -> bool {
        let Some(until) = self.until else {
            return false;
        };
        if let Some(wait) = until.checked_duration_since(Instant::now()) {
            tx.wake_after(wait);
            return false;
        }
        self.indicator = false;
        self.until = None;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 72)]
    fn zoom_and_pan_never_expose_space_past_an_edge(
        size: [u16; 2],
        cursor: [u8; 2],
        shifts: Vec<[i16; 2]>,
    ) {
        let size = size.map(|x| f32::from(x) + 1.);
        let g = Geometry {
            size,
            paper: size,
            actual: 2.,
        };
        let anchor = [
            size[0] * f32::from(cursor[0]) / 255.,
            size[1] * f32::from(cursor[1]) / 255.,
        ];
        let mut v = Viewport::default();
        v.zoom_to(g, anchor, 3.);
        for (p, start) in anchor.into_iter().zip(v.origin(g)) {
            assert!(((p - start) / v.zoom - p).abs() < 0.02);
        }
        for shift in shifts {
            v.pan(g, shift.map(f32::from));
            for (p, length) in v.origin(g).into_iter().zip(size) {
                assert!(p <= 0. && p + length * v.zoom >= length);
            }
        }
        v.zoom_to(g, anchor, 1.);
        assert_eq!(v.origin(g), [0., 0.]);
    }

    #[test]
    fn pinch_keeps_source_point_under_cursor_and_pan_stops_at_edges() {
        let g = Geometry {
            size: [400., 300.],
            paper: [400., 300.],
            actual: 3.,
        };
        let mut v = Viewport::default();
        v.zoom_to(g, [150., 100.], 2.);
        assert_eq!(v.origin(g), [-150., -100.]);
        v.pan(g, [900., -900.]);
        assert_eq!(v.origin(g), [0., -300.]);
        v.zoom_to(g, [50., 60.], 1.);
        assert_eq!(v.origin(g), [0., 0.]);
    }
}
