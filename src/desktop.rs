use crate::settings::Corner;
use crate::{State, document::color, drag, icons, ui};
use rune::{
    Align, App, AppHandle, Availability, Color, Cursor, Curve, Cx, DisplayTarget, DragOutcome,
    Easing, El, Icon, OverlayHandle, OverlayInput, OverlayOptions, OverlaySpec, Pixels, ScreenEdge,
    TextStyle, Transition, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, el, icon, row, text,
};
use std::time::{Duration, Instant};

const REVEAL: Curve = Curve::tween(0.16, Easing::ENTER);
const RETREAT: Curve = Curve::tween(0.11, Easing::EASE);
const CORNER: f32 = 12.;
const PAD: f32 = 18.;
const GAP: f32 = 10.;
const MIN_HEIGHT: f32 = 82.;
const BOUNDS: (f32, f32) = (
    282.,
    2. * PAD + (MIN_HEIGHT + GAP) * crate::HISTORY as f32 - GAP,
);
const LIFETIME: Duration = Duration::from_secs(12);
const IDLE: Duration = Duration::from_secs(10);
const READING: &str = "Reading…";
const SHOW_PROGRESS: Duration = Duration::from_millis(180);
const CONFIRM: Duration = Duration::from_millis(440);
const REFLOW: Curve = Curve::tween(0.095, Easing::ENTER);
const CLOSE: Curve = Curve::tween(0.09, Easing::EASE);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Dismiss,
    Edit,
    Copy,
    Text,
    Save,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Phase {
    #[default]
    Idle,
    Hover,
    Dragging,
    Pending(&'static str),
    Busy(&'static str),
    Confirm(&'static str),
    NoText,
}

struct Card {
    id: u64,
    image: Pixels,
    drag: drag::Source,
    keep: bool,
    light: bool,
    phase: Phase,
    deadline: Option<Instant>,
}

impl Card {
    fn new(id: u64, image: Pixels) -> Self {
        Self {
            id,
            keep: false,
            light: is_light(&image),
            image,
            drag: drag::Source::default(),
            phase: Phase::Idle,
            deadline: None,
        }
    }

    fn set_phase(&mut self, phase: Phase, delay: Option<Duration>, tx: &mut Tx) {
        self.phase = phase;
        self.deadline = delay.map(|duration| {
            tx.wake_after(duration);
            Instant::now() + duration
        });
    }
}

// Keep the occupied slot fixed while the pointer rests on its close button.
// Otherwise a portrait following a wide crop would move the button out from under it.
#[derive(Clone, Copy)]
struct Slot {
    anchor: u64,
    index: usize,
    size: (f32, f32),
    limit: f32,
}

// A native drag can outlive its thumbnail. Keep both the payload and the
// original selection until the destination reports the outcome.
struct Transfer {
    source: u64,
    anchor: u64,
    members: Vec<u64>,
    files: Option<tempfile::TempDir>,
}

pub struct Preview {
    app: AppHandle<State>,
    cards: Vec<Card>,
    selected: Vec<u64>,
    layout: crate::combine::Layout,
    transfer: Option<Transfer>,
    repeat: Option<(u64, Slot)>,
    closing: Vec<u64>,
    pub auto_dismiss: bool,
    pub corner: Corner,
    pub save_folder: String,
}

impl Preview {
    fn new(app: AppHandle<State>) -> Self {
        Self {
            app,
            cards: Vec::new(),
            selected: vec![],
            layout: Default::default(),
            transfer: None,
            repeat: None,
            closing: Vec::new(),
            auto_dismiss: false,
            corner: Corner::default(),
            save_folder: crate::Preferences::default().folder_label(),
        }
    }

    fn card(&mut self, id: u64) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.id == id)
    }

    pub fn sync(&mut self, images: Vec<(u64, Pixels)>, tx: &mut Tx) {
        // Keep hover, progress and deadlines attached to their original capture.
        tx.animated();
        tx.motion_curve(REFLOW);
        // Ignore a snapshot sent before the app acknowledged a rapid click.
        self.closing
            .retain(|id| images.iter().any(|(image_id, _)| id == image_id));
        self.cards = images
            .into_iter()
            .filter(|(id, _)| !self.closing.contains(id))
            .map(|(id, image)| {
                if let Some(index) = self.cards.iter().position(|card| card.id == id) {
                    self.cards.swap_remove(index)
                } else {
                    let mut card = Card::new(id, image);
                    card.set_phase(Phase::Idle, self.auto_dismiss.then_some(LIFETIME), tx);
                    card
                }
            })
            .collect();
        self.selected
            .retain(|id| self.cards.iter().any(|c| c.id == *id));
        if let Some((id, slot)) = self.repeat
            && self.cards.get(slot.index).map(|card| card.id) != Some(id)
        {
            self.release_slot(tx);
        }
    }

    pub fn attach_png(&mut self, id: u64, png: Vec<u8>) {
        if let Some(card) = self.card(id) {
            card.drag.png = png;
        }
    }

    fn drag_item(&self, id: u64, size: (f32, f32)) -> Option<rune::DragItem> {
        let card = self.cards.iter().find(|c| c.id == id)?;
        if self.transfer.is_some() || !matches!(card.phase, Phase::Idle | Phase::Hover) {
            return None;
        }
        if self.selected.len() > 1 && self.selected.contains(&id) {
            let batch = self
                .selected
                .iter()
                .map(|id| {
                    self.cards
                        .iter()
                        .find(|c| c.id == *id && matches!(c.phase, Phase::Idle | Phase::Hover))
                        .map(|c| &c.drag)
                })
                .collect::<Option<Vec<_>>>()?;
            return card.drag.batch(&batch, &card.image, size, CORNER);
        }
        card.drag.item(&card.image, size, CORNER)
    }

    fn look(&self, id: u64, inside: bool) {
        #[cfg(target_os = "macos")]
        self.app.update(move |s, _| s.hover_card(id, inside));
        #[cfg(not(target_os = "macos"))]
        let _ = (id, inside);
    }

    fn toggle(&mut self, id: u64, tx: &mut Tx) {
        if let Some(i) = self.selected.iter().position(|v| *v == id) {
            self.selected.remove(i);
            self.reset(id, tx);
        } else if let Some(card) = self.card(id)
            && matches!(card.phase, Phase::Idle | Phase::Hover)
        {
            card.deadline = None;
            self.selected.push(id);
        }
        tx.animated();
    }
    fn start_drag(&mut self, id: u64, tx: &mut Tx) {
        self.look(id, false);
        let Some(card) = self.cards.iter().find(|c| c.id == id) else {
            return;
        };
        let members = if self.selected.contains(&id) {
            self.selected.clone()
        } else {
            vec![id]
        };
        let anchor = self
            .repeat
            .filter(|(target, _)| *target == id)
            .map_or(id, |(_, slot)| slot.anchor);
        let files = card.drag.take_file();
        for card in &mut self.cards {
            if members.contains(&card.id) {
                tx.animated();
                card.set_phase(Phase::Dragging, None, tx);
            }
        }
        self.transfer = Some(Transfer {
            source: id,
            anchor,
            members,
            files,
        });
    }

    fn end_drag(&mut self, id: u64, outcome: DragOutcome, tx: &mut Tx) {
        let Some(Transfer { members, files, .. }) = self.transfer.take_if(|t| t.source == id)
        else {
            return;
        };
        if outcome == DragOutcome::Cancelled {
            tx.animated();
            for member in members {
                self.reset(member, tx);
            }
            return;
        }
        self.app.update(move |s, tx: &mut Tx| {
            s.preview_dropped(id, files, tx);
            for member in members {
                if member != id {
                    s.preview_action(member, Action::Dismiss)
                }
            }
        });
    }

    fn release_slot(&mut self, tx: &mut Tx) {
        if let Some((id, _)) = self.repeat.take() {
            tx.animated();
            tx.motion_curve(REVEAL);
            if let Some(card) = self.card(id)
                && card.phase == Phase::Idle
            {
                self.reset(id, tx);
            }
        }
    }

    fn close(&mut self, id: u64, slot: Slot, tx: &mut Tx) {
        let Some(card) = self.cards.get(slot.index) else {
            return;
        };
        if card.id != id {
            return;
        }
        // Retire locally on release. The next click doesn't need an app round trip.
        self.look(id, false);
        self.cards.remove(slot.index);
        self.selected.retain(|i| *i != id);
        self.closing.push(id);
        self.repeat = self
            .cards
            .get_mut(slot.index)
            .filter(|next| matches!(next.phase, Phase::Idle | Phase::Hover))
            .map(|next| {
                next.phase = Phase::Hover;
                next.deadline = None;
                (next.id, slot)
            });
        tx.animated();
        tx.motion_curve(REFLOW);
        self.app
            .update(move |s, _| s.preview_action(id, Action::Dismiss));
    }

    pub fn set_auto_dismiss(&mut self, enabled: bool, tx: &mut Tx) {
        self.auto_dismiss = enabled;
        for card in &mut self.cards {
            if card.phase == Phase::Idle {
                card.set_phase(Phase::Idle, enabled.then_some(LIFETIME), tx);
            }
        }
    }

    pub fn resume(&mut self, tx: &mut Tx) {
        // No pointer-leave event is guaranteed while a panel is ordered out.
        self.release_slot(tx);
        for card in &mut self.cards {
            if card.phase == Phase::Hover {
                card.set_phase(Phase::Idle, self.auto_dismiss.then_some(IDLE), tx);
            } else if let Some(deadline) = card.deadline {
                tx.wake_after(deadline.saturating_duration_since(Instant::now()));
            }
        }
    }

    pub fn reset(&mut self, id: u64, tx: &mut Tx) {
        let delay = self.auto_dismiss.then_some(IDLE);
        if let Some(card) = self.card(id) {
            card.set_phase(Phase::Idle, delay, tx);
        }
    }

    fn hover(&mut self, id: u64, inside: bool, tx: &mut Tx) {
        let delay = (!inside && self.auto_dismiss).then_some(IDLE);
        if let Some(card) = self.card(id)
            && matches!(card.phase, Phase::Idle | Phase::Hover)
        {
            tx.animated();
            card.set_phase(if inside { Phase::Hover } else { Phase::Idle }, delay, tx);
            self.look(id, inside);
        }
    }

    pub fn dispatch(&mut self, id: u64, action: Action, tx: &mut Tx) {
        let Some(card) = self.card(id) else { return };
        if !matches!(card.phase, Phase::Idle | Phase::Hover) {
            return;
        }
        card.keep = action == Action::Copy && tx.mods().alt;
        match action {
            Action::Text => card.set_phase(Phase::Pending(READING), Some(SHOW_PROGRESS), tx),
            Action::Copy => card.set_phase(Phase::Pending("Copying…"), Some(SHOW_PROGRESS), tx),
            Action::Save => card.set_phase(Phase::Pending("Saving…"), Some(SHOW_PROGRESS), tx),
            Action::Edit | Action::Dismiss => card.deadline = None,
        }
        self.look(id, false);
        self.app.update(move |s, _| s.preview_action(id, action));
    }

    pub fn no_text(&mut self, id: u64, tx: &mut Tx) {
        if let Some(card) = self.card(id) {
            tx.animated();
            card.set_phase(Phase::NoText, Some(Duration::from_millis(1400)), tx);
        }
    }

    pub fn confirm(&mut self, id: u64, text: &'static str, tx: &mut Tx) {
        if let Some(card) = self.card(id)
            && matches!(card.phase, Phase::Pending(_) | Phase::Busy(_))
        {
            tx.animated();
            card.set_phase(Phase::Confirm(text), Some(CONFIRM), tx);
        }
    }

    fn poll(&mut self, _: f64, tx: &mut Tx) -> bool {
        let now = Instant::now();
        let mut changed = false;
        for card in &mut self.cards {
            let Some(deadline) = card.deadline else {
                continue;
            };
            if card.phase == Phase::Idle && self.selected.contains(&card.id) {
                card.deadline = None;
                continue;
            }
            if deadline > now {
                tx.wake_after(deadline - now);
                continue;
            }
            changed = true;
            card.deadline = None;
            if let Phase::Pending(message) = card.phase {
                tx.animated();
                card.phase = Phase::Busy(message);
            } else if card.phase == Phase::NoText
                || (matches!(card.phase, Phase::Confirm(_)) && card.keep)
            {
                card.keep = false;
                tx.animated();
                card.set_phase(Phase::Idle, self.auto_dismiss.then_some(IDLE), tx);
            } else {
                let id = card.id;
                self.app
                    .update(move |s, _| s.preview_action(id, Action::Dismiss));
            }
        }
        changed
    }
}

// Sample once per capture. The thumbnail can be a bright document on a dark desktop.
fn is_light(image: &Pixels) -> bool {
    image
        .with_rgba(|w, h, bytes| {
            let mut total = 0.;
            for row in 0..8 {
                for col in 0..8 {
                    let x = (2 * col + 1) * w / 16;
                    let y = (2 * row + 1) * h / 16;
                    let i = ((y * w + x) * 4) as usize;
                    total += 0.213 * bytes[i] as f32
                        + 0.715 * bytes[i + 1] as f32
                        + 0.072 * bytes[i + 2] as f32;
                }
            }
            total > 64. * 150.
        })
        .unwrap_or(false)
}

fn frost(w: f32, h: f32, s: &Card, solid: bool) -> El {
    let pane = el()
        .key("frost")
        .absolute(0., 0.)
        .size(w, h)
        .radius(CORNER)
        .transition(Transition::opacity())
        .transition_motion(REVEAL, RETREAT);
    let tint = if s.light {
        color(0xf5f6f9)
    } else {
        color(0x17181e)
    };
    if solid {
        return pane.fill(tint);
    }
    // Only the captured image is sampled. The desktop never shows through the preview.
    pane.backdrop_blur(3.5).linear_gradient(
        std::f32::consts::PI,
        [
            (0., tint.alpha(0.70)),
            (
                0.43,
                tint.alpha(if matches!(s.phase, Phase::Busy(_) | Phase::Confirm(_)) {
                    0.72
                } else {
                    0.26
                }),
            ),
            (0.83, tint.alpha(0.66)),
            (1., tint.alpha(0.76)),
        ],
    )
}

fn action_button(
    id: u64,
    action: Action,
    name: &str,
    glyph: &'static Icon,
    ink: Color,
    compact: bool,
    save_folder: &str,
) -> El {
    let button = ui::button(name, name)
        .size(if compact { 36. } else { 72. }, 30.)
        .gap(5.)
        .hover(ink.alpha(0.13))
        .press(ink.alpha(0.18))
        .on_press(move |s: &mut Preview, tx: &mut Tx| s.dispatch(id, action, tx))
        .child(icon(glyph, if compact { 16. } else { 14. }).color(ink));
    let button = if action == Action::Save {
        button.help(format!("Save to {save_folder}"))
    } else {
        button.help("Copy to clipboard · Option-click to keep preview")
    };
    if compact {
        button
    } else {
        button.child(text(name).font(TextStyle::new(12., 480.)).color(ink))
    }
}

fn controls(id: u64, w: f32, h: f32, ink: Color, save_folder: &str) -> El {
    let compact = w < 164.;
    let width = if compact { 76. } else { 148. };
    row()
        .key("actions")
        .transition(Transition::offset(0., 2.).combined(Transition::opacity()))
        .transition_motion(REVEAL, RETREAT)
        .size(width, 30.)
        .absolute((w - width) * 0.5, h - 37.)
        .gap(4.)
        .child(action_button(
            id,
            Action::Copy,
            "Copy",
            &icons::COPY,
            ink,
            compact,
            save_folder,
        ))
        .child(action_button(
            id,
            Action::Save,
            "Save",
            &icons::SAVE,
            ink,
            compact,
            save_folder,
        ))
}

fn combine_controls(s: &Preview, w: f32, h: f32, ink: Color) -> El {
    let layout = s.layout;
    let compact = w < 160.;
    let label = if compact {
        layout.icon()
    } else {
        layout.name()
    };
    row()
        .absolute(4., h - 37.)
        .size(w - 8., 30.)
        .gap(2.)
        .center()
        .child(
            ui::button("layout", "Change arrangement")
                .help(format!(
                    "{} · {} px · {}. Click for layout, Shift for gap, Option for background",
                    layout.name(),
                    layout.gap,
                    layout.background()
                ))
                .size(if compact { 32. } else { 72. }, 28.)
                .on_press(|p: &mut Preview, tx: &mut Tx| p.layout.cycle(tx.mods()))
                .child(text(label).font(TextStyle::new(12., 550.)).color(ink)),
        )
        .child(
            ui::button("combine", "Combine selected images")
                .size(if compact { 32. } else { 70. }, 28.)
                .fill(ink.alpha(0.13))
                .on_press(|p: &mut Preview| {
                    let ids = p.selected.clone();
                    let layout = p.layout;
                    p.app.update(move |s, _| s.combine(ids, layout))
                })
                .child(
                    text(if compact { "+" } else { "Combine" })
                        .font(TextStyle::new(12., 580.))
                        .color(ink),
                ),
        )
}

fn thumbnail_size((w, h): (u32, u32), limit: f32) -> (f32, f32) {
    let fit = (246. / w as f32).min(limit.min(186.) / h as f32);
    // Keep room for two icon targets on very thin crops. Fit preserves the entire image.
    (
        (w as f32 * fit).round().max(88.),
        (h as f32 * fit).round().max(MIN_HEIGHT),
    )
}

fn preview(s: &Preview, cx: &mut Cx<Preview>) -> El {
    let (width, height) = cx.window_size();
    stack_view(s, cx, width, height)
}

fn stack_view(s: &Preview, cx: &mut Cx<Preview>, width: f32, height: f32) -> El {
    let mut group = el().size(width, height);
    let count = s.cards.len().max(1) as f32;
    let limit = s
        .repeat
        .map(|(_, slot)| slot.limit)
        .unwrap_or_else(|| ((height - 2. * PAD + GAP) / count - GAP).floor());
    let mut distance = PAD;
    for (index, card) in s.cards.iter().enumerate() {
        let pinned = s.repeat.filter(|(id, _)| *id == card.id);
        let (w, h) = pinned
            .map(|(_, slot)| slot.size)
            .unwrap_or_else(|| thumbnail_size(card.image.size(), limit));
        let x = if s.corner.left() {
            PAD
        } else {
            width - PAD - w
        };
        let y = if s.corner.top() {
            distance
        } else {
            height - distance - h
        };
        let slot = Slot {
            anchor: pinned.map_or(card.id, |(_, slot)| slot.anchor),
            index,
            size: (w, h),
            limit,
        };
        let ink = if card.light {
            color(0x141418)
        } else {
            Color::WHITE
        };
        let tile = card_view(card, cx, slot, s, ink, pinned.is_some());
        group = group.child(tile.absolute(x, y));
        // A slot owns input and controls. The images can slide underneath them.
        let id = card.id;
        let anchor = s
            .transfer
            .as_ref()
            .filter(|t| t.source == id)
            .map_or(slot.anchor, |t| t.anchor);
        let mut tools = el()
            .key(format!("tools-{anchor}"))
            .paint_order(1)
            .absolute(x, y)
            .size(w, h)
            .transition(Transition::identity())
            .on_hover_change(move |p: &mut Preview, inside, tx: &mut Tx| p.hover(id, inside, tx))
            .child(
                el().key("edit")
                    .role("button")
                    .label("Hold Space to enlarge, P to pin, click to edit or drag screenshot to another app")
                    .absolute(0., 0.)
                    .size(w, h)
                    .hit()
                    .cursor(Cursor::Pointer)
                    .drag_out(move |p: &Preview| p.drag_item(id, (w, h)))
                    .on_drag_start(move |p: &mut Preview, tx: &mut Tx| p.start_drag(id, tx))
                    .on_drag_end(move |p: &mut Preview, outcome, tx: &mut Tx| p.end_drag(id, outcome, tx))
                    .on_press(move |s: &mut Preview, tx: &mut Tx| {
                        if tx.mods().cmd {
                            s.toggle(id, tx)
                        } else {
                            s.dispatch(id, Action::Edit, tx)
                        }
                    }),
            );
        if card.phase != Phase::Dragging
            && (pinned.is_some() || matches!(card.phase, Phase::Hover | Phase::Pending(_)))
        {
            tools = tools
                .child(if s.selected.len() >= 2 && s.selected.contains(&id) {
                    combine_controls(s, w, h, ink)
                } else {
                    controls(id, w, h, ink, &s.save_folder)
                })
                .child(close_button(id, slot, ink).absolute(5., 5.))
                .child(
                    ui::button("copy-text", "Copy text")
                        .absolute(w - 31., 5.)
                        .size(26., 26.)
                        .radius(8.)
                        .help("Copy text from screenshot")
                        .transition(Transition::opacity())
                        .transition_motion(REVEAL, CLOSE)
                        .hover(ink.alpha(0.14))
                        .press(ink.alpha(0.21))
                        .child(icon(&icons::COPY_TEXT, 16.).color(ink))
                        .on_press(move |p: &mut Preview, tx: &mut Tx| {
                            p.dispatch(id, Action::Text, tx)
                        }),
                );
        }
        if card.phase == Phase::Busy(READING) {
            tools = tools.child(close_button(id, slot, ink).absolute(5., 5.));
        }
        group = group.child(tools);
        distance += h + GAP;
    }
    // Rune looks up on_drag_end by its original element path. If history
    // evicts the source, retain just that path without a visible hit target.
    if let Some(t) = &s.transfer
        && !s.cards.iter().any(|card| card.id == t.source)
    {
        let id = t.source;
        group = group.child(
            el().key(format!("tools-{}", t.anchor))
                .absolute(0., 0.)
                .size(0., 0.)
                .child(el().key("edit").on_drag_end(
                    move |p: &mut Preview, outcome, tx: &mut Tx| p.end_drag(id, outcome, tx),
                )),
        );
    }
    group
}

fn close_button(id: u64, slot: Slot, ink: Color) -> El {
    ui::button("dismiss", "Dismiss")
        .size(26., 26.)
        .radius(13.)
        .hover(ink.alpha(0.14))
        .press(ink.alpha(0.21))
        .transition(Transition::opacity())
        .transition_motion(REVEAL, CLOSE)
        .on_hover_change(move |p: &mut Preview, inside, tx: &mut Tx| {
            if !inside
                && p.repeat
                    .is_some_and(|(_, target)| target.index == slot.index)
            {
                p.release_slot(tx);
            }
        })
        .on_press(move |p: &mut Preview, tx: &mut Tx| p.close(id, slot, tx))
        .child(icon(&icons::CLOSE, 15.).icon_stroke_scale(1.15).color(ink))
}

fn card_view(
    s: &Card,
    cx: &mut Cx<Preview>,
    slot: Slot,
    stack: &Preview,
    ink: Color,
    pinned: bool,
) -> El {
    let id = s.id;
    let (w, h) = slot.size;
    let contrast = cx.system_increased_contrast();
    let direction = if stack.corner.left() { -1. } else { 1. };
    let complete = matches!(s.phase, Phase::Confirm(_));
    let entry = Transition::offset(6. * direction, 0.).combined(Transition::opacity());
    let exit = Transition::offset(direction * if complete { 38. } else { 18. }, 0.)
        .combined(Transition::scale(if complete { 0.91 } else { 0.97 }))
        .combined(Transition::opacity());
    let mut group = el()
        .key(format!("preview-{id}"))
        .opacity(if s.phase == Phase::Dragging { 0.4 } else { 1. })
        .size(w, h)
        .transition(Transition::asymmetric(entry, exit))
        .transition_motion(REVEAL, if complete { REVEAL } else { CLOSE })
        .child(
            el().key("thumbnail")
                .absolute(0., 0.)
                .size(w, h)
                .radius(CORNER)
                .fill(if s.light {
                    color(0xf3f3f5)
                } else {
                    color(ui::DARK)
                })
                .pixels_fit(&s.image, rune::SurfaceFit::Fit)
                .shadow(4., 12., Color::BLACK.alpha(0.33)),
        );
    if s.phase != Phase::Dragging && (s.phase != Phase::Idle || pinned) {
        group = group.child(frost(w, h, s, contrast || cx.system_reduced_transparency()));
    }
    let message = match s.phase {
        Phase::Busy(message) | Phase::Confirm(message) => Some(message),
        Phase::NoText => Some(crate::ocr::EMPTY),
        _ => None,
    };
    if let Some(message) = message {
        let mut notice = row()
            .key(if complete { "notice" } else { "progress" })
            .role("status")
            .label(message)
            .transition(Transition::scale(0.96))
            .transition_motion(REVEAL, RETREAT)
            .size(w, h)
            .absolute(0., 0.)
            .gap(4.)
            .center();
        if complete && w >= 110. {
            notice = notice.child(icon(&icons::CHECK, 16.).color(ink));
        }
        group = group.child(notice.child(text(message).font(TextStyle::new(12., 500.)).color(ink)));
    }
    let rim = el().absolute(0., 0.).size(w, h).radius(CORNER);
    let rim = if let Some(i) = stack.selected.iter().position(|v| *v == id) {
        group = group.child(
            el().absolute(w - 28., 6.)
                .size(22., 22.)
                .radius(11.)
                .center()
                .fill(color(ui::ACCENT))
                .child(
                    text((i + 1).to_string())
                        .color(color(ui::DARK))
                        .font(TextStyle::new(12., 650.)),
                ),
        );
        rim.border(2., color(ui::ACCENT))
    } else if contrast {
        rim.border(1., ink)
    } else {
        rim.border_gradient(0.75, Color::WHITE.alpha(0.46), Color::WHITE.alpha(0.19))
    };
    group.child(rim)
}

fn spec() -> OverlaySpec<Preview> {
    OverlaySpec::new("Quick preview", BOUNDS, preview)
        .edge(ScreenEdge::Bottom)
        .margin(4.)
        .align(Align::Start)
        .inset(4.)
        .interactive(true)
}

pub fn overlay(app: &mut App<State>) -> OverlayHandle<Preview> {
    let spec = spec()
        .options(OverlayOptions {
            input: OverlayInput::Regions,
            display: DisplayTarget::UnderPointer,
            exclude_from_capture: true,
            ..Default::default()
        })
        .poll(Preview::poll)
        .on_availability(|s, availability, _| {
            if availability == Availability::Unavailable && !s.cards.is_empty() {
                s.app.open();
            }
        });
    app.overlay(spec, Preview::new(app.handle()))
}

fn tray_icon() -> TrayIcon {
    let mut pixels = Vec::new();
    for y in 0..44 {
        for x in 0..44 {
            let (dx, dy) = ((x as f32 - 21.5).abs(), (y as f32 - 21.5).abs());
            let edge = (dx - 9.).max(0.).hypot((dy - 9.).max(0.));
            let bracket = ((edge - 6.).abs() - 1.6).max(5. - dx.min(dy));
            let lens = (dx.hypot(dy) - 6.5).abs() - 1.6;
            let alpha = (0.5 - bracket.min(lens)).clamp(0., 1.);
            pixels.extend_from_slice(&[0, 0, 0, (alpha * 255.) as u8]);
        }
    }
    TrayIcon::rgba(44, 44, pixels).template(true)
}

fn toggle_auto_dismiss(s: &mut State, _: &mut Tx) {
    let mut prefs = s.preferences.clone();
    prefs.auto_dismiss = !prefs.auto_dismiss;
    s.change_preferences(prefs);
}

pub fn menu(
    keys: &crate::shortcuts::Bindings,
    auto_dismiss: bool,
    has_cards: bool,
    has_area: bool,
) -> Vec<TrayItem> {
    let mut items: Vec<_> = crate::shortcuts::COMMANDS
        .iter()
        .enumerate()
        .map(|(i, c)| {
            TrayItem::action(c.id, format!("{}      {}", c.title, keys.label(i)))
                .enabled(c.id != "repeat" || has_area)
        })
        .collect();
    items.extend([
        TrayItem::Separator,
        TrayItem::action("dismiss", "Dismiss All Previews").enabled(has_cards),
        TrayItem::check("auto-dismiss", "Auto-Dismiss Previews", auto_dismiss),
        TrayItem::Separator,
        TrayItem::action("open", "Open RuneShot"),
        TrayItem::action("settings", "Settings…      ⌘,"),
        TrayItem::action("quit", "Quit RuneShot"),
    ]);
    items
}

pub fn tray(app: AppHandle<State>, auto_dismiss: bool) -> Option<Tray> {
    let spec = TraySpec::new("local.runeshot.app", "RuneShot", tray_icon())
        .tooltip("Open RuneShot · Right-click to capture")
        .menu(menu(&Default::default(), auto_dismiss, false, false));
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => app.open(),
        TrayEvent::Menu(id) => match id.as_str() {
            "dismiss" => app.update(|s, _| s.dismiss_all()),
            "auto-dismiss" => app.update(toggle_auto_dismiss),
            "open" => app.open(),
            "settings" => app.update(|s, _| s.open_settings()),
            "quit" => app.quit(),
            key => {
                if let Some(command) = crate::shortcuts::command(key) {
                    app.update(move |s, _| (command.run)(s))
                }
            }
        },
        _ => {}
    })
    .inspect_err(|e| eprintln!("Menu bar unavailable: {e}"))
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{AppSpec, Env, Runtime};

    #[test]
    fn cancelled_batch_survives_eviction_of_its_source() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        let pictures = |last: u64| {
            (last - crate::HISTORY as u64 + 1..=last)
                .rev()
                .map(|id| (id, solid(4, 4, id as u8)))
                .collect()
        };
        let full = crate::HISTORY as u64;
        rt.update(|p, tx: &mut Tx| {
            p.sync(pictures(full), tx);
            for id in [1, 2] {
                p.attach_png(id, vec![id as u8]);
                p.toggle(id, tx);
            }
        });
        rt.frame(0.);
        let item = rt.state.drag_item(1, (120., 80.)).unwrap();
        rt.update(|p, tx: &mut Tx| {
            p.start_drag(1, tx);
            p.sync(pictures(full + 1), tx);
        });
        rt.frame(0.5);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("tools-1") && !e.exiting)
        );
        assert!(item.paths().iter().all(|p| p.exists()));
        rt.update(|p, tx: &mut Tx| {
            p.end_drag(2, DragOutcome::Cancelled, tx);
            assert!(p.transfer.is_some());
            p.end_drag(1, DragOutcome::Cancelled, tx);
            assert_eq!(p.selected, [2]);
            assert_eq!(p.card(2).unwrap().phase, Phase::Idle);
            assert!(p.drag_item(2, (120., 80.)).is_some());
        });
        assert!(item.paths().iter().all(|p| !p.exists()));
    }

    fn sample() -> Preview {
        let app = App::new(AppSpec::new(
            "Test host",
            (880., 580.),
            State::new,
            ui::view,
        ));
        let mut p = Preview::new(app.handle());
        let image = State::new().sample.source;
        p.cards.push(Card::new(1, image));
        p
    }

    fn expire(rt: &mut Runtime<Preview>) {
        rt.update(|p, tx: &mut Tx| {
            assert!(p.cards[0].deadline.is_some());
            p.cards[0].deadline = Some(Instant::now());
            assert!(p.poll(0., tx));
            assert!(p.cards[0].deadline.is_none());
            assert!(!p.poll(0., tx));
            // Simulate the app retiring the card that just timed out.
            p.sync(vec![], tx);
        });
        rt.frame(0.02);
    }

    #[test]
    fn corner_preview_stays_clear_until_hover_and_retires_after_confirmation() {
        assert_eq!(spec().edge, ScreenEdge::Bottom);
        assert_eq!(spec().align, Align::Start);
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.frame(0.);
        assert!(rt.find("Copy").is_none() && rt.find("dismiss").is_none());
        let (x, y) = rt.find("thumbnail").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.02);
        assert_eq!(rt.state.cards[0].phase, Phase::Hover);
        assert!(rt.state.cards[0].deadline.is_none());
        assert!(rt.find("Copy").is_some() && rt.find("Save").is_some());
        crate::tests::click(&mut rt, "Save");
        assert_eq!(rt.state.cards[0].phase, Phase::Pending("Saving…"));
        assert!(rt.find("progress").is_none());
        rt.update(|p, tx: &mut Tx| p.confirm(1, "Saved", tx));
        rt.frame(0.02);
        assert!(rt.find("notice").is_some());
        expire(&mut rt);
        assert!(rt.state.cards.is_empty());
    }

    #[test]
    fn preview_actions_receive_clicks_over_the_thumbnail() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.frame(0.);
        let (x, y) = rt.find("thumbnail").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.02);
        crate::tests::click(&mut rt, "Copy");
        assert_eq!(rt.state.cards[0].phase, Phase::Pending("Copying…"));
    }

    #[test]
    fn idle_previews_survive_hover_and_capture_by_default() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.frame(0.);
        let (x, y) = rt.find("thumbnail").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.1);
        rt.pointer_leave();
        rt.frame(0.1);
        rt.update(|p, tx: &mut Tx| {
            assert_eq!(p.cards[0].phase, Phase::Idle);
            assert!(p.cards[0].deadline.is_none());
            p.resume(tx);
            assert!(p.cards[0].deadline.is_none());
            assert!(!p.poll(100., tx));
        });
        assert!(rt.find("thumbnail").is_some());
    }

    #[test]
    fn hovering_pauses_expiry_and_leaving_restores_the_clear_thumbnail() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.update(|p, tx: &mut Tx| {
            p.set_auto_dismiss(true, tx);
        });
        rt.frame(0.);
        assert!(rt.state.cards[0].deadline.unwrap() > Instant::now() + IDLE);
        let (x, y) = rt.find("thumbnail").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.02);
        assert!(rt.state.cards[0].deadline.is_none());
        rt.pointer_move(0., 0.);
        rt.frame(0.02);
        assert_eq!(rt.state.cards[0].phase, Phase::Idle);
        assert!(rt.state.cards[0].deadline.is_some());
        assert!(rt.find("Copy").is_none());
        expire(&mut rt);
        assert!(rt.state.cards.is_empty());
    }

    #[test]
    fn auto_dismiss_toggles_idle_cards_without_interrupting_a_copy_or_hover() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.update(|p, tx: &mut Tx| {
            p.sync((1..=3).map(|id| (id, solid(120, 80, 190))).collect(), tx);
            p.dispatch(2, Action::Copy, tx);
            let progress = p.cards[1].deadline;
            p.hover(3, true, tx);
            p.set_auto_dismiss(true, tx);
            assert!(p.cards[0].deadline.is_some());
            assert_eq!(p.cards[1].deadline, progress);
            assert!(p.cards[2].deadline.is_none());
            p.set_auto_dismiss(false, tx);
            assert!(p.cards[0].deadline.is_none());
            assert_eq!(p.cards[1].deadline, progress);
            assert_eq!(p.cards[2].phase, Phase::Hover);
        });
    }

    #[test]
    fn capturing_again_preserves_each_existing_timer() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.update(|p, tx: &mut Tx| {
            p.set_auto_dismiss(true, tx);
            let earlier = Instant::now() + Duration::from_secs(2);
            p.cards[0].deadline = Some(earlier);
            p.sync(
                vec![(2, solid(100, 50, 80)), (1, p.cards[0].image.clone())],
                tx,
            );
            p.resume(tx);
            assert_eq!(p.cards[1].deadline, Some(earlier));
            assert!(p.cards[0].deadline.unwrap() > earlier);
            p.hover(2, true, tx);
            p.cards[1].deadline = Some(Instant::now());
            assert!(p.poll(0., tx));
            assert_eq!(p.cards[0].phase, Phase::Hover);
            assert!(p.cards[0].deadline.is_none());
        });
    }

    #[test]
    fn menu_checkmark_and_dismiss_availability_follow_the_stack() {
        for enabled in [true, false] {
            for active in [true, false] {
                let items = menu(&Default::default(), enabled, active, active);
                assert!(items.contains(
                    &TrayItem::action("repeat", "Repeat Last Area      ⌃⇧7").enabled(active)
                ));
                assert!(items.contains(&TrayItem::check(
                    "auto-dismiss",
                    "Auto-Dismiss Previews",
                    enabled
                )));
                assert!(items.contains(
                    &TrayItem::action("dismiss", "Dismiss All Previews").enabled(active)
                ));
            }
        }
    }

    #[test]
    fn slow_exports_show_progress_and_ignore_duplicate_clicks() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.frame(0.);
        rt.update(|p, tx: &mut Tx| {
            p.dispatch(1, Action::Copy, tx);
            p.dispatch(1, Action::Save, tx);
            p.dispatch(1, Action::Edit, tx);
            assert_eq!(p.cards[0].phase, Phase::Pending("Copying…"));
            p.cards[0].deadline = Some(Instant::now());
            assert!(p.poll(0., tx));
            assert_eq!(p.cards[0].phase, Phase::Busy("Copying…"));
            assert!(p.cards[0].deadline.is_none());
        });
        rt.frame(0.02);
        assert!(rt.find("progress").is_some());
        rt.update(|p, tx: &mut Tx| p.confirm(1, "Copied", tx));
        rt.frame(0.02);
        assert_eq!(rt.state.cards[0].phase, Phase::Confirm("Copied"));
        assert!(rt.find("notice").is_some());
    }

    #[test]
    fn rapid_hover_reversals_keep_one_set_of_working_controls() {
        for reduced in [true, false] {
            let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
            rt.set_system_reduced_motion(reduced);
            rt.frame(0.);
            let (x, y) = rt.find("thumbnail").unwrap();
            for _ in 0..4 {
                rt.pointer_move(x, y);
                rt.frame(0.03);
                rt.pointer_leave();
                rt.frame(0.03);
            }
            rt.pointer_move(x, y);
            rt.frame(0.02);
            let elements = rt.elements();
            for key in ["frost", "Copy", "Save", "dismiss"] {
                assert_eq!(
                    elements
                        .iter()
                        .filter(|e| !e.exiting && e.key.as_deref() == Some(key))
                        .count(),
                    1
                );
            }
            crate::tests::click(&mut rt, "Save");
            assert_eq!(rt.state.cards[0].phase, Phase::Pending("Saving…"));
        }
    }

    #[test]
    fn six_cards_are_left_aligned_and_only_the_target_shows_progress() {
        let mut p = sample();
        p.cards = (1..=6)
            .rev()
            .map(|id| Card::new(id, solid(120, 80, 120)))
            .collect();
        let mut rt = Runtime::new(p, preview, BOUNDS, Env::default());
        rt.frame(0.);
        let mut bottom = BOUNDS.1 - PAD;
        for id in (1..=6).rev() {
            let key = format!("preview-{id}");
            let [x, y, _w, h] = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(&key))
                .unwrap()
                .rect;
            assert_eq!(x, PAD);
            assert_eq!(y + h, bottom);
            assert!(y >= PAD && h >= MIN_HEIGHT);
            bottom = y - GAP;
        }
        let (x, y) = rt.find("preview-2").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.2);
        crate::tests::click(&mut rt, "Copy");
        rt.update(|p, tx: &mut Tx| {
            assert_eq!(p.card(2).unwrap().phase, Phase::Pending("Copying…"));
            p.confirm(6, "Copied", tx);
            assert_eq!(p.card(6).unwrap().phase, Phase::Idle);
            p.confirm(2, "Copied", tx);
            assert_eq!(p.card(2).unwrap().phase, Phase::Confirm("Copied"));
            assert!(
                p.cards
                    .iter()
                    .filter(|c| c.id != 2)
                    .all(|c| c.phase == Phase::Idle)
            );
        });
    }

    fn mixed_stack(corner: Corner) -> Runtime<Preview> {
        let mut p = sample();
        p.corner = corner;
        p.cards = [
            (210, 80),
            (50, 160),
            (120, 120),
            (180, 80),
            (95, 130),
            (240, 60),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (w, h))| Card::new(i as u64 + 1, solid(w, h, if i % 2 == 0 { 45 } else { 200 })))
        .collect();
        let mut rt = Runtime::new(p, preview, BOUNDS, Env::default());
        rt.frame(0.);
        rt
    }

    fn rest_on_close(rt: &mut Runtime<Preview>, card: &str) -> (f32, f32) {
        let (x, y) = rt.find(card).unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.02);
        rt.frame(0.20);
        let (x, y) = rt.find("dismiss").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.02);
        (x, y)
    }

    fn press_here(rt: &mut Runtime<Preview>, (x, y): (f32, f32)) {
        rt.pointer_down(x, y);
        rt.frame(0.016);
        rt.pointer_up(x, y);
        rt.frame(0.016);
    }

    #[test]
    fn repeat_clicks_during_motion_retire_one_card_each_in_every_corner() {
        for corner in [
            Corner::BottomLeft,
            Corner::BottomRight,
            Corner::TopLeft,
            Corner::TopRight,
        ] {
            for reduced in [false, true] {
                let mut rt = mixed_stack(corner);
                rt.set_system_reduced_motion(reduced);
                let here = rest_on_close(&mut rt, "preview-1");
                for id in 1..=6 {
                    press_here(&mut rt, here);
                    assert_eq!(
                        rt.state.cards.len(),
                        6 - id,
                        "{corner:?}, click {id}, reduced {reduced}"
                    );
                    if id < 6 {
                        assert_eq!(rt.find("dismiss"), Some(here));
                        assert_eq!(rt.state.cards[0].id, id as u64 + 1);
                    }
                }
                assert!(rt.state.repeat.is_none());
            }
        }
    }

    #[test]
    fn leaving_the_close_button_restores_the_next_cards_natural_shape() {
        let mut rt = mixed_stack(Corner::BottomLeft);
        let here = rest_on_close(&mut rt, "preview-1");
        press_here(&mut rt, here);
        rt.frame(0.25);
        assert!(rt.state.repeat.is_some());
        rt.pointer_move(1., 1.);
        rt.frame(0.016);
        rt.frame(0.30);
        assert!(rt.state.repeat.is_none());
        assert!(rt.find("dismiss").is_none());
        let next = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("preview-2") && !e.exiting)
            .unwrap();
        assert_eq!(next.rect[2], 88.);
        assert!(next.rect[3] > MIN_HEIGHT);
    }

    #[test]
    fn stale_refresh_during_a_repeat_cannot_bring_back_a_dismissed_image() {
        let mut rt = mixed_stack(Corner::BottomLeft);
        let here = rest_on_close(&mut rt, "preview-3");
        press_here(&mut rt, here);
        press_here(&mut rt, here);
        rt.update(|p, tx: &mut Tx| {
            let cards = [1, 2, 4, 5, 6]
                .into_iter()
                .map(|id| (id, solid(80, 40, 120)))
                .collect();
            p.sync(cards, tx);
            assert_eq!(
                p.cards.iter().map(|c| c.id).collect::<Vec<_>>(),
                [1, 2, 5, 6]
            );
            assert_eq!(p.closing, [4]);
            assert_eq!(p.repeat.unwrap().0, 5);
        });
    }

    #[test]
    fn only_a_drag_on_the_image_starts_a_native_transfer() {
        let doc = crate::document::Document::decode(crate::tests::PNG, "Test").unwrap();
        for target in ["edit", "Copy", "Save", "copy-text", "dismiss"] {
            let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
            rt.state.cards[0] = Card::new(1, doc.source.clone());
            rt.state.attach_png(1, crate::tests::PNG.to_vec());
            rt.frame(0.);
            let (x, y) = rt.find("thumbnail").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.25);
            let (x, y) = rt.find(target).unwrap();
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_move(x + 2., y);
            assert!(!rt.events.iter().any(|e| e.starts_with("drag-out ")));
            rt.pointer_move(x + 12., y);
            rt.frame(0.02);
            assert_eq!(
                rt.events.iter().any(|e| e.starts_with("drag-out ")),
                target == "edit",
                "{target}"
            );
            // The headless host doesn't take the drag, so Rune cancels it.
            if target == "edit" {
                assert!(
                    rt.events
                        .iter()
                        .any(|e| e.starts_with("drag-end Cancelled "))
                );
                assert_eq!(rt.state.cards[0].phase, Phase::Idle);
            }
        }
    }

    #[test]
    fn cancelled_batch_preserves_selection_and_releases_files() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.update(|p, tx: &mut Tx| {
            p.sync(
                vec![
                    (1, solid(10, 10, 1)),
                    (2, solid(4, 4, 2)),
                    (3, solid(4, 4, 3)),
                ],
                tx,
            );
            for id in [2, 1] {
                p.attach_png(id, vec![1]);
                p.toggle(id, tx)
            }
            let item = p.drag_item(2, (120., 80.)).unwrap();
            p.start_drag(2, tx);
            assert_eq!(p.cards[2].phase, Phase::Idle);
            p.end_drag(2, DragOutcome::Cancelled, tx);
            assert_eq!(p.selected, [2, 1]);
            assert!(p.cards.iter().all(|c| c.phase == Phase::Idle));
            assert!(item.paths().iter().all(|p| !p.exists()));
        });
    }
    #[test]
    fn selected_drag_exports_separate_files_in_selection_order() {
        let mut s = sample();
        let mut card = Card::new(42, solid(4, 4, 255));
        card.drag.png = vec![42];
        s.cards[0].drag.png = vec![10];
        s.selected = vec![42, s.cards[0].id];
        s.cards.push(card);
        let item = s.drag_item(42, (120., 80.)).unwrap();
        assert_eq!(item.paths().len(), 2);
        let picture = image::load_from_memory(item.drag_image().unwrap().png_data())
            .unwrap()
            .to_rgba8();
        assert!(
            picture
                .pixels()
                .any(|p| p[0] == 255 && p[1] == 152 && p[2] == 104)
        );
        for (p, value) in item.paths().iter().zip([42, 10]) {
            assert_eq!(std::fs::read(p).unwrap(), vec![value]);
        }
        drop(s.card(42).unwrap().drag.take_file());
        assert!(!item.paths()[0].exists());
    }
    #[test]
    fn cancelling_a_drag_cleans_up_and_rearms_only_its_own_card() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        let png = crate::tests::PNG;
        let doc = crate::document::Document::decode(png, "Test").unwrap();
        rt.update(|p, tx: &mut Tx| {
            p.set_auto_dismiss(true, tx);
            p.sync(vec![(2, doc.source.clone())], tx);
            p.attach_png(2, png.to_vec());
            p.hover(2, true, tx);
            let size = thumbnail_size(doc.source.size(), 186.);
            let item = p.drag_item(2, size).unwrap();
            assert_eq!(item.operations(), rune::DragOperations::COPY);
            assert_eq!(item.png_data().unwrap(), png);
            let path = &item.paths()[0];
            assert_eq!(path.extension().unwrap(), "png");
            assert_eq!(std::fs::read(path).unwrap(), png);
            let visual = image::load_from_memory(item.drag_image().unwrap().png_data()).unwrap();
            assert_eq!((visual.width(), visual.height()), (372, 372));
            p.start_drag(2, tx);
            p.hover(2, false, tx);
            p.sync(vec![(3, solid(20, 20, 255)), (2, doc.source.clone())], tx);
            assert_eq!(p.cards[1].phase, Phase::Dragging);
            assert!(p.cards[1].deadline.is_none());
            assert!(p.drag_item(2, size).is_none());
            let other = p.cards[0].deadline;
            p.end_drag(2, DragOutcome::Cancelled, tx);
            assert!(!path.exists());
            assert_eq!(p.cards[0].deadline, other);
            assert_eq!(p.cards[1].phase, Phase::Idle);
            assert!(p.cards[1].deadline.is_some());
            assert_eq!(p.drag_item(2, size).unwrap().png_data().unwrap(), png);
            p.start_drag(2, tx);
            p.end_drag(2, DragOutcome::Cancelled, tx);
            p.dispatch(2, Action::Save, tx);
            assert!(p.drag_item(2, size).is_none());
        });
    }

    #[test]
    fn empty_text_result_returns_the_card_without_dismissing() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.frame(0.);
        let (x, y) = rt.find("thumbnail").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.2);
        crate::tests::click(&mut rt, "copy-text");
        assert_eq!(rt.state.cards[0].phase, Phase::Pending(READING));
        rt.update(|p, tx: &mut Tx| {
            p.no_text(1, tx);
            assert_eq!(p.cards[0].phase, Phase::NoText);
            p.cards[0].deadline = Some(Instant::now());
            assert!(p.poll(0., tx));
            assert_eq!(p.cards[0].phase, Phase::Idle);
            assert!(p.cards[0].deadline.is_none());
        });
    }

    #[test]
    fn changing_stack_keeps_progress_and_ignores_stale_completions() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.update(|p, tx: &mut Tx| {
            p.dispatch(1, Action::Save, tx);
            let image = p.cards[0].image.clone();
            p.sync(vec![(2, solid(48, 48, 0)), (1, image)], tx);
            assert_eq!(p.cards[1].phase, Phase::Pending("Saving…"));
            p.sync(vec![(2, solid(48, 48, 0))], tx);
            p.confirm(1, "Saved", tx);
            assert_eq!(p.cards.len(), 1);
            assert_eq!(p.cards[0].id, 2);
            assert_eq!(p.cards[0].phase, Phase::Idle);
            assert!(p.cards[0].deadline.is_none());
        });
    }

    fn solid(w: u32, h: u32, value: u8) -> Pixels {
        let image = Pixels::new();
        image.set(w, h, [value, value, value, 255].repeat((w * h) as usize));
        image
    }

    #[test]
    fn all_targets_fit_inside_portraits_and_thin_strips() {
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        for (i, (w, h)) in [(1, 200), (480, 1), (64, 64), (120, 75), (1, 1)]
            .into_iter()
            .enumerate()
        {
            rt.pointer_move(0., 0.);
            rt.frame(0.2);
            rt.update(|p, tx: &mut Tx| p.sync(vec![(i as u64 + 2, solid(w, h, 248))], tx));
            rt.frame(0.2);
            let (x, y) = rt.find("thumbnail").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.2);
            rt.frame(0.3);
            let elements = rt.elements();
            let rect = |name| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(name))
                    .unwrap()
                    .rect
            };
            let [x, y, width, height] = rect("thumbnail");
            for name in ["dismiss", "Copy", "Save", "copy-text"] {
                let [left, top, bw, bh] = rect(name);
                assert!(
                    left >= x + 4.
                        && top >= y + 4.
                        && left + bw <= x + width - 4.
                        && top + bh <= y + height - 4.,
                    "{name} on {w} × {h}"
                );
                assert!(bw >= 26. && bh >= 26.);
            }
            assert!(rt.state.cards[0].light);
        }
    }

    #[test]
    fn frost_adapts_to_the_image_and_to_accessibility_preferences() {
        assert!(is_light(&solid(1, 1, 255)));
        assert!(!is_light(&solid(37, 13, 28)));
        let mut rt = Runtime::new(sample(), preview, BOUNDS, Env::default());
        rt.frame(0.);
        assert!(rt.find("frost").is_none());
        let (x, y) = rt.find("thumbnail").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.02);
        rt.frame(0.3);
        let blur = |rt: &Runtime<Preview>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("frost"))
                .unwrap()
                .backdrop_blur
        };
        assert!(blur(&rt) > 0.);
        rt.set_system_reduced_transparency(true);
        rt.frame(0.1);
        assert_eq!(blur(&rt), 0.);
        rt.set_system_reduced_transparency(false);
        rt.set_system_increased_contrast(true);
        rt.frame(0.1);
        assert_eq!(blur(&rt), 0.);
    }

    #[test]
    fn thumbnail_preserves_aspect_ratio_in_both_orientations() {
        assert_eq!(thumbnail_size((1000, 500), 186.), (246., 123.));
        assert_eq!(thumbnail_size((500, 1000), 186.), (93., 186.));
    }

    fn stack_scene() -> AppSpec<Preview> {
        AppSpec::new(
            "Preview stack",
            BOUNDS,
            || {
                let mut p = sample();
                for (id, path) in [(2, "target/home.png"), (3, "target/markup.png")] {
                    let doc = crate::capture::load(path.as_ref(), "Sample").unwrap();
                    p.cards.push(Card::new(id, doc.source));
                }
                p.cards.swap(0, 1);
                p
            },
            |s, cx| {
                el().w_full()
                    .h_full()
                    .gradient(color(0xece9e8), color(0xb9becb))
                    .child(preview(s, cx))
            },
        )
    }

    #[test]
    #[ignore = "requires Metal and the home and markup snapshots from docs/development.md"]
    fn render_preview_stack() {
        App::new(stack_scene())
            .args(
                [
                    "--snap",
                    "target/stack.png",
                    "--scale",
                    "2",
                    "--script",
                    "scripts/stack.json",
                    "--at",
                    "0.56",
                ]
                .map(String::from),
            )
            .run();
    }

    #[test]
    #[ignore = "requires Metal, ffmpeg and the home and markup snapshots"]
    fn render_stack_motion() {
        let mut spec = stack_scene();
        // Simulate a successful write without saving anything to the user's folder.
        spec.poll = Some(|p, time, tx: &mut Tx| {
            let Some(card) = p.cards.first() else {
                return false;
            };
            if matches!(card.phase, Phase::Pending(_)) {
                p.confirm(card.id, "Saved", tx);
                return true;
            }
            if matches!(card.phase, Phase::Confirm(_)) && time >= 0.75 + CONFIRM.as_secs_f64() {
                p.sync(
                    p.cards
                        .iter()
                        .skip(1)
                        .map(|c| (c.id, c.image.clone()))
                        .collect(),
                    tx,
                );
                return true;
            }
            false
        });
        App::new(spec)
            .args(
                [
                    "--scale",
                    "2",
                    "--script",
                    "scripts/stack.json",
                    "--video",
                    "target/stack.mp4",
                    "--frames",
                    "153",
                    "--fps",
                    "60",
                    "--strip",
                    "target/stack-frames.png",
                    "--every",
                    "12",
                    "--cols",
                    "5",
                ]
                .map(String::from),
            )
            .run();
    }

    #[test]
    #[ignore = "requires Metal, renders the bundled image only"]
    fn render_sample_preview() {
        App::new(AppSpec::new("Preview", (282., 222.), sample, preview))
            .args(
                [
                    "--snap",
                    "target/preview.png",
                    "--scale",
                    "2",
                    "--at",
                    "0.65",
                    "--script",
                    "scripts/preview.json",
                ]
                .map(String::from),
            )
            .run();
    }

    #[test]
    #[ignore = "requires Metal and ffmpeg, replays a sample without touching the clipboard"]
    fn render_preview_motion() {
        let mut spec = AppSpec::new("Preview motion", (320., 218.), sample, |s, cx| {
            el().w_full()
                .h_full()
                .gradient(color(0xece9e8), color(0xb9becb))
                .child(stack_view(s, cx, 282., 222.).absolute(19., -34.))
        });
        // Only the overlay runs here. Simulate the app's clipboard completion callback.
        spec.poll = Some(|p, _, tx: &mut Tx| {
            if matches!(p.cards[0].phase, Phase::Pending(_)) {
                p.confirm(1, "Copied", tx);
                return true;
            }
            false
        });
        App::new(spec)
            .args(
                [
                    "--scale",
                    "2",
                    "--script",
                    "scripts/preview.json",
                    "--video",
                    "target/preview.mp4",
                    "--frames",
                    "240",
                    "--fps",
                    "60",
                    "--strip",
                    "target/preview-frames.png",
                    "--crop",
                    "32,42,256,134",
                    "--every",
                    "20",
                    "--cols",
                    "3",
                ]
                .map(String::from),
            )
            .run();
    }
}

#[cfg(test)]
pub(crate) mod tear;
