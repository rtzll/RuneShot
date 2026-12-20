//! Vision boxes are normalized to the flattened, cropped image, independent of zoom.
use crate::{
    Job, State,
    ocr::{self, Word},
};
use rune::{Drag, El, Key, Phase, Shape, Tx};
pub struct Selection {
    pub words: Vec<Word>,
    range: Option<(usize, usize)>,
}
impl Selection {
    // Vision may return whole columns in sequence. Sort by visual rows for
    // drag selection so adjacent cells do not select content on other rows.
    pub fn from_words(mut words: Vec<Word>) -> Self {
        let center = |w: &Word| w.rect[1] + w.rect[3] / 2.;
        words.sort_by(|a, b| center(a).total_cmp(&center(b)));
        let mut start = 0;
        let mut line = 0;
        while start < words.len() {
            let first = &words[start];
            let end = start
                + words[start..]
                    .iter()
                    .take_while(|w| {
                        (center(w) - center(first)).abs() <= first.rect[3].min(w.rect[3]) * 0.52
                    })
                    .count()
                    .max(1);
            let row = &mut words[start..end];
            row.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
            for w in row {
                w.line = line;
            }
            line += 1;
            start = end;
        }
        Self { words, range: None }
    }
    fn contains(&self, i: usize) -> bool {
        self.range
            .is_some_and(|(a, b)| (a.min(b)..=a.max(b)).contains(&i))
    }
    pub fn text(&self) -> String {
        let mut line = None;
        let mut s = String::new();
        for (i, w) in self.words.iter().enumerate() {
            if self.contains(i) {
                if let Some(last) = line {
                    s.push(if w.line == last { ' ' } else { '\n' })
                }
                s.push_str(&w.text);
                line = Some(w.line);
            }
        }
        s
    }
    pub fn overlay(&self, w: f32, h: f32) -> El {
        let mut shape = Shape::new();
        for (i, word) in self.words.iter().enumerate() {
            let [x, y, a, b] = word.rect;
            let selected = self.contains(i);
            let alert = crate::sensitive::suggest(&word.text);
            let ink = crate::document::color(if alert { 0xff774d } else { 0x5badff });
            shape = shape.rounded_rect(
                if selected || alert {
                    [x * w, y * h, a * w, b * h]
                } else {
                    [x * w, (y + b) * h, a * w, 1.5]
                },
                2.,
                ink.alpha(if selected {
                    0.55
                } else if alert {
                    0.32
                } else {
                    0.75
                }),
            );
        }
        rune::canvas(shape).absolute(0., 0.).size(w, h)
    }
    pub fn drag(&mut self, d: &Drag) {
        if d.cancelled() {
            self.range = None;
            return;
        }
        let distance = |word: &Word| {
            let [x, y, w, h] = word.rect;
            (d.x - d.x.clamp(x * d.w, (x + w) * d.w)).hypot(d.y - d.y.clamp(y * d.h, (y + h) * d.h))
        };
        let Some((i, _)) = self
            .words
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        else {
            return;
        };
        let start = if d.phase == Phase::Down {
            i
        } else {
            self.range.map_or(i, |r| r.0)
        };
        self.range = Some((start, i))
    }
}
impl State {
    pub fn read_words(&mut self) {
        if !self.ready_to_export() {
            return;
        }
        let Some(app) = self.app.clone() else { return };
        self.clear_selection();
        let token = self.edit_generation;
        let doc = self.current().snapshot();
        self.busy = Some(Job::Text);
        std::thread::spawn(move || {
            let result = doc.png().and_then(|png| ocr::scan(&png));
            app.update(move |s, _| {
                s.busy = None;
                if s.accepts_overlay(token) {
                    match result {
                        Ok(r) if !r.words.is_empty() => {
                            s.reading = Some(Selection::from_words(r.words));
                            s.status = "Drag over words · ⌘C to copy · Esc to finish".into()
                        }
                        Ok(_) => s.status = ocr::EMPTY.into(),
                        Err(e) => s.status = e,
                    }
                }
                s.run_next_export()
            })
        });
    }
    pub fn reading_key(&mut self, key: &Key, tx: &mut Tx) -> bool {
        let Some(r) = &mut self.reading else {
            return false;
        };
        match key {
            Key::Command('c') => {
                let text = r.text();
                if !text.is_empty() {
                    tx.copy_then(text, |s: &mut State, res, _| {
                        s.status = res
                            .map(|_| "Text copied · Esc to finish".into())
                            .unwrap_or_else(|e| e.to_string())
                    })
                }
            }
            Key::Command('a') => r.range = Some((0, r.words.len().saturating_sub(1))),
            Key::Escape => {
                self.clear_selection();
                self.status.clear()
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 48)]
    fn ocr_order_and_drag_direction_do_not_change_the_selected_text(order: [u8; 9], ends: [u8; 2]) {
        let mut indices = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        indices.sort_by_key(|&i| order[i]);
        let words = indices
            .into_iter()
            .map(|i| Word {
                text: i.to_string(),
                line: i,
                rect: [(i % 3) as f32 * 0.25, (i / 3) as f32 * 0.15, 0.12, 0.06],
            })
            .collect();
        let mut selection = Selection::from_words(words);
        let [a, b] = ends.map(|x| usize::from(x % 9));
        let mut expected = String::new();
        for i in a.min(b)..=a.max(b) {
            if !expected.is_empty() {
                expected.push(if i % 3 == 0 { '\n' } else { ' ' });
            }
            expected.push_str(&i.to_string());
        }
        for range in [(a, b), (b, a)] {
            selection.range = Some(range);
            assert_eq!(selection.text(), expected);
        }
    }

    #[test]
    fn column_order_does_not_leak_intervening_words() {
        let word = |text: &str, x, y| Word {
            text: text.into(),
            line: 0,
            rect: [x, y, 0.12, 0.06],
        };
        let mut r = Selection::from_words(vec![
            word("a", 0., 0.2),
            word("private", 0., 0.5),
            word("b", 0.5, 0.19),
        ]);
        r.range = Some((0, 1));
        assert_eq!(r.text(), "a b");
    }
    #[test]
    fn reverse_selection_preserves_line_breaks() {
        let r = Selection {
            words: ["one", "two", "three", "four"]
                .into_iter()
                .enumerate()
                .map(|(i, w)| Word {
                    text: w.into(),
                    line: i / 2,
                    rect: [0.; 4],
                })
                .collect(),
            range: Some((3, 1)),
        };
        assert_eq!(r.text(), "two\nthree four");
    }
}
