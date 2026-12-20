//! The editor stores inverse operations. The oracle instead keeps complete
//! versions, including flattened pixels, so undo cannot hide a corrupt layer.
use super::Scenario;
use crate::{Document, Mark, Tool, document::Point, label::Label};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, expect_eq};

#[derive(Serialize, Deserialize)]
pub(super) enum Edit {
    Draw(String),
    MaskPair,
    Move(usize),
    Delete(usize),
    Undo,
    Redo,
}

struct Version {
    layers: Vec<(&'static str, Vec<Point>)>,
    pixels: RgbaImage,
}

pub(super) struct Editor {
    doc: Document,
    versions: Vec<Version>,
    cursor: usize,
}

impl Editor {
    fn mark(&self, tool: Tool, offset: f32) -> Mark {
        let f = self.doc.frame();
        let x = f.x as f32 + offset;
        let y = f.y as f32 + 1.;
        let mut m = Mark::start(tool, 0x2277cc, 2., [x, y]);
        m.extend([x + 8., y + 6.]);
        match tool {
            Tool::Crop => m.extend([(f.right() - 1) as f32, (f.bottom() - 1) as f32]),
            Tool::Pen => m.extend([x + 10., y]),
            Tool::Number => {
                m.width = 10.;
                m.number(1);
            }
            Tool::Text => m.label = Label::new("Hi".into(), 10, m.rgb, false, true),
            _ => {}
        }
        m
    }
    fn render(&self) -> Result<RgbaImage, Failure> {
        self.doc.render().map_err(|e| Failure::assert("render", e))
    }
}

impl Scenario for Editor {
    const ID: &'static str = "editor";
    type Action = Edit;
    fn start() -> Self {
        let pixels = RgbaImage::from_fn(36, 24, |x, y| Rgba([x as u8, y as u8, 88, 255]));
        Self {
            doc: Document::from_image(pixels.clone(), "Fixture"),
            versions: vec![Version {
                layers: vec![],
                pixels,
            }],
            cursor: 0,
        }
    }

    fn choices(&self) -> Vec<Choice<Edit>> {
        use Edit::*;
        let f = self.doc.frame();
        let mut events = vec![
            Choice::exact(Undo).weight(6),
            Choice::exact(Redo).weight(4),
            Choice::exact(MaskPair).weight(2),
        ];
        for tool in Tool::ALL {
            if tool != Tool::Crop || (f.w > 24 && f.h > 16) {
                events.push(Choice::exact(Draw(tool.name().into())));
            }
        }
        for (i, mark) in self.doc.edits.iter().enumerate() {
            if mark.tool != Tool::Crop {
                events.extend([Delete(i), Move(i)].map(Choice::exact));
            }
        }
        events
    }

    fn step(&mut self, action: Edit) -> Result<(), Failure> {
        use Edit::*;
        let mut layers = self.versions[self.cursor].layers.clone();
        let layer = |m: &Mark| (m.tool.name(), m.points.clone());
        match action {
            Undo => {
                self.doc.undo();
                self.cursor = self.cursor.saturating_sub(1);
                return Ok(());
            }
            Redo => {
                self.doc.redo();
                self.cursor = (self.cursor + 1).min(self.versions.len() - 1);
                return Ok(());
            }
            Draw(name) => {
                let tool = Tool::ALL
                    .into_iter()
                    .find(|t| t.name() == name)
                    .ok_or_else(|| Failure::assert("tool", name))?;
                let m = self.mark(tool, 1.);
                layers.push(layer(&m));
                self.doc.commit(m);
            }
            MaskPair => {
                let pair = vec![self.mark(Tool::Redact, 1.), self.mark(Tool::Redact, 11.)];
                layers.extend(pair.iter().map(layer));
                self.doc.commit_group(pair);
            }
            Move(i) => {
                let Some(mut mark) = self.doc.edits.get(i).cloned() else {
                    return Ok(());
                };
                let delta = if mark.points[0][0] > self.doc.frame().x as f32 + 1. {
                    -1.
                } else {
                    1.
                };
                for p in &mut mark.points {
                    p[0] += delta;
                }
                layers[i] = layer(&mark);
                self.doc.replace(i, mark);
            }
            Delete(i) => {
                if i >= layers.len() {
                    return Ok(());
                }
                layers.remove(i);
                self.doc.remove(i);
            }
        }
        self.cursor += 1;
        self.versions.truncate(self.cursor);
        self.versions.push(Version {
            layers,
            pixels: self.render()?,
        });
        Ok(())
    }

    fn check(&self) -> Result<(), Failure> {
        let v = &self.versions[self.cursor];
        expect_eq!("undo-depth", self.doc.undo_depth(), self.cursor);
        expect_eq!(
            "redo-available",
            self.doc.can_redo(),
            self.cursor + 1 < self.versions.len()
        );
        let layers: Vec<_> = self
            .doc
            .edits
            .iter()
            .map(|m| (m.tool.name(), &m.points))
            .collect();
        expect_eq!("layer-order", layers, v.layers);
        for (i, m) in self
            .doc
            .edits
            .iter()
            .filter(|m| m.tool == Tool::Number)
            .enumerate()
        {
            expect_eq!(
                "step-number",
                m.label.as_ref().map(|l| &l.text),
                (i + 1).to_string()
            );
        }
        if self.render()? != v.pixels {
            return Err(Failure::assert(
                "version-pixels",
                "Restored image differs from the original version",
            ));
        }
        Ok(())
    }
    fn snapshot(&self) -> Value {
        json!({"depth":self.cursor,"versions":self.versions.len(),"layers":self.versions[self.cursor].layers})
    }
}

#[test]
fn edit_after_undo_discards_the_old_branch() {
    use Edit::*;
    let mut editor = Editor::start();
    for edit in [
        Draw("Number".into()),
        MaskPair,
        Move(0),
        Undo,
        Undo,
        Redo,
        Draw("Crop".into()),
        Redo,
        Delete(0),
        Undo,
    ] {
        editor.step(edit).unwrap();
        editor.check().unwrap();
    }
}
