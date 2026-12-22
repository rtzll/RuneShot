//! One physical keyboard binding per command. Use Rune's runtime registration
//! so a refused replacement leaves the old accelerator working.
use crate::{Mode, Settings, State, document::color, ui};
use objc2_foundation::{NSString, NSUserDefaults};
use rune::{
    AppHandle, Color, El, PhysicalInput, PhysicalKeyCode, Shortcut, ShortcutId, Tx, col, row,
    spacer, text,
};
pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    key: u8,
    pub run: fn(&mut State),
}
pub const COMMANDS: [Command; 8] = [
    Command {
        id: "area",
        title: "Capture Area",
        key: 4,
        run: |s| s.capture(Mode::Area),
    },
    Command {
        id: "precision",
        title: "Adjustable Area",
        key: 8,
        run: |s| s.capture(Mode::Precision),
    },
    Command {
        id: "repeat",
        title: "Repeat Last Area",
        key: 7,
        run: State::repeat_area,
    },
    Command {
        id: "text",
        title: "Copy Text from Area",
        key: 6,
        run: |s| s.capture(Mode::Text),
    },
    Command {
        id: "window",
        title: "Capture Window",
        key: 5,
        run: |s| s.capture(Mode::Window),
    },
    Command {
        id: "scroll",
        title: "Scrolling Capture",
        key: 0,
        run: State::scroll_capture,
    },
    Command {
        id: "screen",
        title: "Capture Main Screen",
        key: 3,
        run: |s| s.capture(Mode::Screen),
    },
    Command {
        id: "restore",
        title: "Restore Last Preview",
        key: 9,
        run: State::restore_last,
    },
];
pub fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}
fn default_key(i: usize) -> Shortcut {
    format!("ctrl+shift+{}", COMMANDS[i].key).parse().unwrap()
}
fn name(i: usize) -> String {
    format!("Shortcut.{}", COMMANDS[i].id)
}
#[derive(Clone)]
pub struct Bindings {
    chords: [Shortcut; COMMANDS.len()],
    ids: [Option<ShortcutId>; COMMANDS.len()],
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            chords: std::array::from_fn(default_key),
            ids: [None; COMMANDS.len()],
        }
    }
}
impl Bindings {
    pub fn capture_label(&self, mode: Mode) -> String {
        let id = match mode {
            Mode::Area => "area",
            Mode::Precision => "precision",
            Mode::Window => "window",
            Mode::Region(_) => "repeat",
            Mode::Text => "text",
            Mode::Screen => "screen",
        };
        let index = COMMANDS
            .iter()
            .position(|c| c.id == id)
            .expect("capture command");
        self.label(index)
    }
    pub fn label(&self, i: usize) -> String {
        self.chords[i].menu_keycaps().join("")
    }
    fn replace(&mut self, app: &AppHandle<State>, i: usize, chord: Shortcut) -> Result<(), String> {
        if self.chords[i] == chord && self.ids[i].is_some() {
            return Ok(());
        }
        chord
            .require_modifier()
            .map_err(|_| "Include Control, Command or Option.")?;
        let run = COMMANDS[i].run;
        let id = app
            .register_shortcut(chord.clone(), move |s, _| run(s))
            .map_err(|_| {
                format!(
                    "{} is unavailable. Try another shortcut.",
                    chord.keycaps().join("")
                )
            })?;
        if let Some(old) = self.ids[i]
            && app.unregister_shortcut(old).is_err()
        {
            let _ = app.unregister_shortcut(id);
            return Err("Couldn’t release the previous shortcut.".into());
        }
        self.ids[i] = Some(id);
        self.chords[i] = chord;
        Ok(())
    }
}
impl State {
    pub fn install_shortcuts(&mut self, app: &AppHandle<State>) {
        let defaults = NSUserDefaults::standardUserDefaults();
        for i in 0..COMMANDS.len() {
            let configured = defaults
                .stringForKey(&NSString::from_str(&name(i)))
                .and_then(|v| v.to_string().parse::<Shortcut>().ok())
                .unwrap_or_else(|| default_key(i));
            self.shortcuts.chords[i] = configured.clone();
            if let Err(e) = self.shortcuts.replace(app, i, configured) {
                self.status = e;
                app.open()
            }
        }
    }
    pub fn sync_bindings(&self, error: Option<String>) {
        let keys = self.shortcuts.clone();
        if let Some(panel) = &self.settings {
            panel.update(move |p, _| {
                p.bindings = keys;
                p.shortcut_error = error;
            });
        }
        self.update_menu()
    }
}
impl Settings {
    fn record(&mut self, i: usize, event: &PhysicalInput) -> bool {
        if self.recording != Some(i) {
            return false;
        }
        let PhysicalInput::Key {
            key,
            mods,
            pressed: true,
            repeat: false,
            ..
        } = *event
        else {
            return true;
        };
        if key == PhysicalKeyCode::Escape {
            self.recording = None;
            return true;
        }
        let chord = if key == PhysicalKeyCode::Backspace {
            default_key(i)
        } else if let Ok(chord) = Shortcut::from_physical_key(key, mods) {
            chord
        } else {
            return true;
        };
        self.recording = None;
        if let Some(app) = self.owner.clone() {
            app.clone().update(move |s, _| {
                let result = s.shortcuts.replace(&app, i, chord.clone());
                if result.is_ok() {
                    runeshot_macos::store_string(&name(i), &chord.to_string());
                }
                s.sync_bindings(result.err())
            })
        }
        true
    }
}
pub fn view(s: &Settings) -> El {
    let mut panel = col()
        .w_full()
        .h_full()
        .px(20.)
        .fill(color(ui::PANEL))
        .child(
            row()
                .w_full()
                .h(44.)
                .center_y()
                .window_drag()
                .child(spacer())
                .child(text("Keyboard shortcuts").color(Color::WHITE))
                .child(spacer())
                .child(
                    ui::button("done", "Done")
                        .w(60.)
                        .child(text("Done").color(color(ui::ACCENT)))
                        .on_press(|s: &mut Settings| {
                            s.shortcuts_open = false;
                            s.recording = None
                        }),
                ),
        );
    for (i, c) in COMMANDS.iter().enumerate() {
        let recording = s.recording == Some(i);
        panel = panel.child(
            row()
                .w_full()
                .h(39.)
                .center_y()
                .px(12.)
                .child(
                    text(c.title)
                        .font(rune::TextStyle::new(13., 480.))
                        .color(Color::WHITE),
                )
                .child(spacer())
                .child(
                    ui::button(c.id, c.title)
                        .size(138., 30.)
                        .fill(Color::WHITE.alpha(0.08))
                        .child(
                            text(if recording {
                                "Press keys…".into()
                            } else {
                                s.bindings.label(i)
                            })
                            .color(if recording {
                                color(ui::ACCENT)
                            } else {
                                Color::WHITE
                            }),
                        )
                        .on_press(move |s: &mut Settings, tx: &mut Tx| {
                            s.shortcut_error = None;
                            s.recording = Some(i);
                            tx.focus(c.id, true)
                        })
                        .on_focus_lost(move |s: &mut Settings, _| {
                            if s.recording == Some(i) {
                                s.recording = None
                            }
                        })
                        .on_physical_input(move |s: &mut Settings, e, _| s.record(i, e)),
                ),
        );
    }
    panel.child(
        text(
            s.shortcut_error
                .as_deref()
                .unwrap_or("Click a shortcut to change it. Delete resets it. Esc cancels."),
        )
        .font(rune::TextStyle::new(12., 500.))
        .color(color(if s.shortcut_error.is_some() {
            ui::ACCENT
        } else {
            ui::MUTED
        })),
    )
}
/// Exercise the same native registration path as startup without saving
/// preferences, taking a screenshot or requiring accessibility access.
#[cfg(debug_assertions)]
pub fn check(app: rune::App<State>) {
    let app = app.windowless().accessory().keep_running();
    let owner = app.handle();
    app.handle().update(move |s, _| {
        s.install_shortcuts(&owner);
        let bindings = &mut s.shortcuts;
        if bindings.ids.iter().any(Option::is_none) {
            eprintln!("Shortcut registration failed: {}", s.status);
            std::process::exit(1);
        }
        let first = bindings.chords[0].clone();
        let other = bindings.chords[1].clone();
        let original = bindings.ids[0];
        assert!(bindings.replace(&owner, 0, other).is_err());
        assert_eq!(bindings.ids[0], original);
        assert_eq!(bindings.chords[0], first);
        for id in bindings.ids.iter().flatten() {
            owner
                .unregister_shortcut(*id)
                .expect("release registered shortcut");
        }
        eprintln!(
            "Registered and released {} shortcuts. Conflict preserved the original binding.",
            COMMANDS.len()
        );
        owner.quit();
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_distinct_and_round_trip() {
        let keys = Bindings::default();
        for (i, k) in keys.chords.iter().enumerate() {
            assert!(!keys.chords[..i].contains(k));
            assert_eq!(k.to_string().parse::<Shortcut>().unwrap(), *k);
            assert!(k.require_modifier().is_ok());
        }
    }
}
