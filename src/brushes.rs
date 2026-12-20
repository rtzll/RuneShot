//! Persist only small style preferences, independently of image history.
use crate::{State, Tool, document::COLORS};
use objc2_foundation::{NSUserDefaults, ns_string};
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Brushes {
    last: String,
    styles: std::collections::BTreeMap<String, (usize, usize)>,
}
impl State {
    pub fn load_brushes(&mut self) {
        if let Some(raw) =
            NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("Brushes"))
            && let Ok(styles) = serde_json::from_str::<Brushes>(&raw.to_string())
        {
            self.brushes = styles;
            let last = Tool::ALL
                .into_iter()
                .find(|t| t.name() == self.brushes.last)
                .unwrap_or_default();
            self.use_brush(last);
        }
    }
    pub fn use_brush(&mut self, tool: Tool) {
        self.tool = tool;
        if let Some(&(c, w)) = self.brushes.styles.get(tool.name())
            && c < COLORS.len()
            && w < 3
        {
            self.color = c;
            self.weight = w;
        }
        self.set_brush(self.color, self.weight);
    }
    pub fn set_brush(&mut self, color: usize, weight: usize) {
        self.color = color;
        self.weight = weight;
        self.brushes.last = self.tool.name().into();
        self.brushes
            .styles
            .insert(self.brushes.last.clone(), (color, weight));
        if self.app.is_some()
            && !rune::is_headless()
            && let Ok(json) = serde_json::to_string(&self.brushes)
        {
            runeshot_macos::store_string("Brushes", &json);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brush_choices_survive_roundtrip_and_ignore_invalid_values() {
        let mut s = State::new();
        s.set_brush(2, 2);
        s.use_brush(Tool::Box);
        s.set_brush(3, 0);
        s.brushes = serde_json::from_str(&serde_json::to_string(&s.brushes).unwrap()).unwrap();
        s.use_brush(Tool::Arrow);
        assert_eq!((s.color, s.weight), (2, 2));
        s.brushes.styles.insert("Box".into(), (500, 3));
        s.use_brush(Tool::Box);
        assert_eq!((s.color, s.weight), (2, 2));
    }
}
