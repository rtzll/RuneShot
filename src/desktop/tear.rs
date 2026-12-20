//! Model the changing list by capture ID. The native destination decides
//! when a drag ends, independently of incoming captures and evictions.
use super::{BOUNDS, DragOutcome, Phase, Preview, Slot};
use crate::{HISTORY, State, tear::Scenario, ui};
use rune::{App, AppSpec, Pixels, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, expect_eq};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) enum Event {
    Capture,
    Close(u64),
    Toggle(u64),
    Hover(u64),
    Leave(u64),
    Begin(u64),
    Cancel,
    Drop,
    Refresh,
    AutoDismiss,
}

pub(crate) struct Stack {
    preview: Preview,
    newest: u64,
    visible: Vec<u64>,
    selected: Vec<u64>,
    drag: Option<(u64, Vec<u64>)>,
}

impl Stack {
    fn sync(&mut self) {
        let images = self
            .visible
            .iter()
            .map(|&id| {
                let image = Pixels::new();
                image.set(1, 1, vec![id as u8, 0, 0, 255]);
                (id, image)
            })
            .collect();
        self.preview.sync(images, &mut Tx::default());
    }
}

impl Scenario for Stack {
    const ID: &'static str = "previews";
    type Action = Event;

    fn start() -> Self {
        let app = App::new(AppSpec::new("Preview test", BOUNDS, State::new, ui::view));
        Self {
            preview: Preview::new(app.handle()),
            newest: 0,
            visible: vec![],
            selected: vec![],
            drag: None,
        }
    }

    fn choices(&self) -> Vec<Choice<Event>> {
        use Event::*;
        let mut choices = vec![Choice::exact(Capture).weight(4)];
        if self.visible.is_empty() && self.drag.is_none() {
            return choices;
        }
        choices.extend([Refresh, AutoDismiss].map(Choice::exact));
        if self.drag.is_some() {
            choices.extend([Cancel, Drop].map(Choice::exact));
        } else {
            for &id in &self.visible {
                choices.extend([Close(id), Toggle(id), Hover(id), Leave(id)].map(Choice::exact));
                let weight = if self.selected.contains(&id) { 5 } else { 1 };
                choices.push(Choice::exact(Begin(id)).weight(weight));
            }
        }
        choices
    }

    fn step(&mut self, event: Event) -> Result<(), Failure> {
        use Event::*;
        let tx = &mut Tx::default();
        match event {
            Capture => {
                self.newest += 1;
                self.visible.insert(0, self.newest);
                // The six-entry limit counts dismissed documents too.
                self.visible.retain(|&id| self.newest - id < HISTORY as u64);
            }
            Close(id) => {
                let Some(index) = self.visible.iter().position(|&i| i == id) else {
                    return Ok(());
                };
                self.preview.close(
                    id,
                    Slot {
                        anchor: id,
                        index,
                        size: (100., 80.),
                        limit: 80.,
                    },
                    tx,
                );
                // A refresh already in flight cannot resurrect a just-closed card.
                self.sync();
                expect_eq!("closed-card", self.preview.card(id).is_some(), false);
                self.visible.remove(index);
            }
            Toggle(id) => {
                self.preview.toggle(id, tx);
                if self.selected.contains(&id) {
                    self.selected.retain(|&i| i != id);
                } else {
                    self.selected.push(id);
                }
            }
            Hover(id) | Leave(id) => self.preview.hover(id, matches!(event, Hover(_)), tx),
            AutoDismiss => self
                .preview
                .set_auto_dismiss(!self.preview.auto_dismiss, tx),
            Begin(id) => {
                let members = if self.selected.contains(&id) {
                    self.selected.clone()
                } else {
                    vec![id]
                };
                self.preview.start_drag(id, tx);
                self.drag = Some((id, members));
            }
            Cancel | Drop => {
                let Some((id, members)) = self.drag.take() else {
                    return Ok(());
                };
                let outcome = if matches!(event, Drop) {
                    self.visible.retain(|i| !members.contains(i));
                    DragOutcome::Copied
                } else {
                    DragOutcome::Cancelled
                };
                self.preview.end_drag(id, outcome, tx);
            }
            Refresh => {}
        }
        self.selected.retain(|i| self.visible.contains(i));
        if matches!(event, Capture | Close(_) | Drop | Refresh) {
            self.sync();
        }
        Ok(())
    }

    fn check(&self) -> Result<(), Failure> {
        let p = &self.preview;
        expect_eq!(
            "stack-order",
            p.cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            self.visible
        );
        expect_eq!("selection-order", p.selected, self.selected);
        expect_eq!(
            "transfer-members",
            p.transfer.as_ref().map(|t| (t.source, &t.members)),
            self.drag
        );
        for card in &p.cards {
            let moving = self
                .drag
                .as_ref()
                .is_some_and(|(_, ids)| ids.contains(&card.id));
            expect_eq!("drag-participation", card.phase == Phase::Dragging, moving);
            if moving || card.phase == Phase::Hover {
                expect_eq!(
                    "no-expiry-during-interaction",
                    card.deadline.is_some(),
                    false
                );
            }
        }
        Ok(())
    }

    fn snapshot(&self) -> Value {
        let cards: Vec<_> = self
            .preview
            .cards
            .iter()
            .map(|c| (c.id, format!("{:?}", c.phase)))
            .collect();
        json!({"cards":cards, "selection":self.preview.selected,"drag":self.drag})
    }
}

#[test]
fn refresh_during_batch_cancel() {
    use Event::*;
    let mut stack = Stack::start();
    for event in [
        Capture,
        Capture,
        Capture,
        Close(3),
        Toggle(2),
        Toggle(1),
        Begin(1),
        Capture,
        Capture,
        Capture,
        Capture,
        Cancel,
        Refresh,
        Begin(2),
        Drop,
    ] {
        stack.step(event).unwrap();
        stack.check().unwrap();
    }
}
