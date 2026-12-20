//! Suggestions only. Detection sees only Vision's flattened, local result.
//! A suggestion becomes a black rectangle only on explicit acceptance.
use crate::{
    State, Tool,
    document::{Frame, Mark},
    ocr::Word,
};
pub fn suggest(token: &str) -> bool {
    let t = token.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '@'));
    if let Some((name, domain)) = t.split_once('@')
        && !name.is_empty()
        && domain
            .split_once('.')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
    {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    if [
        "sk-",
        "sk_live_",
        "ghp_",
        "github_pat_",
        "akia",
        "xoxb-",
        "xoxp-",
        "api_key=",
        "token=",
        "password=",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix) && t.len() >= prefix.len() + 8)
    {
        return true;
    }
    let digits = t.chars().filter(char::is_ascii_digit).count();
    (13..=19).contains(&digits) && t.chars().all(|c| c.is_ascii_digit() || c == '-')
}
fn cover(word: &Word, frame: Frame) -> Mark {
    let [x, y, w, h] = word.rect;
    let (a, b) = (frame.w as f32, frame.h as f32);
    let at = |x: f32, y: f32| frame.at(x, y, a, b);
    let mut m = Mark::start(Tool::Redact, 0, 1., at(x * a - 3., y * b - 3.));
    m.extend(at((x + w) * a + 3., (y + h) * b + 3.));
    m
}
impl State {
    pub fn cover_suggestions(&mut self) {
        let Some(reading) = self.reading.take() else {
            return;
        };
        let frame = self.current().frame();
        let masks = reading
            .words
            .iter()
            .filter(|w| suggest(&w.text))
            .map(|w| cover(w, frame))
            .collect();
        self.clear_selection();
        self.modify(|doc| doc.commit_group(masks));
        self.status = "Review the result for missed details · ⌘Z to undo".into();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detection_is_conservative_and_group_is_reversible() {
        for t in ["name@example.org", "sk-abcdefgh1234", "1234-5678-9012-3456"] {
            assert!(suggest(t))
        }
        for t in ["@sample", "12.12.2026", "task-123456", "sk-a", "COVE-4827"] {
            assert!(!suggest(t))
        }
        let mut doc = crate::Document::from_image(image::RgbaImage::new(120, 80), "Test");
        let word = Word {
            text: "hello@example.com".into(),
            rect: [0.1, 0.2, 0.3, 0.4],
            line: 0,
        };
        let mask = cover(
            &word,
            Frame {
                x: 10,
                y: 15,
                w: 100,
                h: 50,
            },
        );
        assert_eq!(mask.bounds().x, 17);
        doc.commit_group(vec![mask.clone(), mask]);
        assert_eq!(doc.undo_depth(), 1);
        assert_eq!(doc.render().unwrap()[(24, 30)].0, [0, 0, 0, 255]);
        doc.undo();
        assert!(doc.edits.is_empty());
        doc.redo();
        assert_eq!(doc.edits.len(), 2);
    }
}
