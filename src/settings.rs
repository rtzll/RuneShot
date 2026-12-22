use runeshot_macos::LoginItem;
use std::path::PathBuf;

use crate::{State, document::color, icons, ui};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSURL, NSUserDefaults, ns_string};
use rune::{
    Align, App, AppHandle, AppSpec, Color, ColorScheme, Curve, Cx, Easing, El, FileDialogOptions,
    Key, OverlayPlacement, ScreenEdge, TextStyle, Titlebar, Tx, WindowOptions, WindowSpec, col, el,
    icon, row, spacer, text,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Corner {
    #[default]
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

impl Corner {
    const ALL: [Self; 4] = [
        Self::BottomLeft,
        Self::BottomRight,
        Self::TopLeft,
        Self::TopRight,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::BottomLeft => "Bottom left",
            Self::BottomRight => "Bottom right",
            Self::TopLeft => "Top left",
            Self::TopRight => "Top right",
        }
    }

    pub fn top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    pub fn left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    pub fn placement(self) -> OverlayPlacement {
        OverlayPlacement::Edge {
            edge: if self.top() {
                ScreenEdge::Top
            } else {
                ScreenEdge::Bottom
            },
            align: if self.left() {
                Align::Start
            } else {
                Align::End
            },
            margin: if self.top() { 30. } else { 4. },
            inset: 4.,
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub corner: Corner,
    pub auto_dismiss: bool,
    pub days: u8,
    folder: Option<PathBuf>,
}

impl Preferences {
    pub fn load() -> Self {
        #[cfg(target_os = "macos")]
        {
            let defaults = NSUserDefaults::standardUserDefaults();
            let index = defaults.integerForKey(ns_string!("PreviewCorner"));
            Self {
                corner: Corner::ALL.get(index as usize).copied().unwrap_or_default(),
                days: match defaults.integerForKey(ns_string!("HistoryDays")) {
                    d @ (1 | 7 | 30) => d as u8,
                    _ => 0,
                },
                auto_dismiss: defaults.boolForKey(ns_string!("AutoDismissPreviews")),
                folder: defaults
                    .URLForKey(ns_string!("SaveFolder"))
                    .and_then(|url| url.to_file_path()),
            }
        }
        #[cfg(not(target_os = "macos"))]
        Self::default()
    }

    pub fn store(&self) {
        #[cfg(target_os = "macos")]
        {
            let defaults = NSUserDefaults::standardUserDefaults();
            defaults.setInteger_forKey(self.days as isize, ns_string!("HistoryDays"));
            defaults.setInteger_forKey(self.corner as isize, ns_string!("PreviewCorner"));
            defaults.setBool_forKey(self.auto_dismiss, ns_string!("AutoDismissPreviews"));
            if let Some(path) = &self.folder {
                if let Some(url) = NSURL::from_directory_path(path) {
                    defaults.setURL_forKey(Some(&url), ns_string!("SaveFolder"));
                }
            } else {
                defaults.removeObjectForKey(ns_string!("SaveFolder"));
            }
        }
    }

    pub fn save_folder(&self) -> Option<PathBuf> {
        self.folder
            .clone()
            .or_else(|| std::env::home_dir().map(|home| home.join("Pictures/RuneShot")))
    }

    pub fn folder_label(&self) -> String {
        let Some(folder) = self.save_folder() else {
            return "Choose a folder".into();
        };
        if let Some(home) = std::env::home_dir()
            && let Ok(relative) = folder.strip_prefix(home)
        {
            return PathBuf::from("~").join(relative).display().to_string();
        }
        folder.display().to_string()
    }
}

#[derive(Default)]
pub struct Settings {
    pub(crate) bindings: crate::shortcuts::Bindings,
    pub(crate) recording: Option<usize>,
    pub(crate) shortcut_error: Option<String>,
    pub(crate) shortcuts_open: bool,
    pub(crate) owner: Option<AppHandle<State>>,
    pub prefs: Preferences,
    error: Option<String>,
    login: LoginItem,
    login_failed: bool,
}

impl Settings {
    fn refresh_login(&mut self) {
        if rune::is_headless() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.login = LoginItem::status();
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.login = LoginItem::Unavailable;
        }
        self.login_failed = false;
    }

    fn set_login(&mut self, tx: &mut Tx) {
        if !matches!(self.login, LoginItem::On | LoginItem::Off) {
            return;
        }
        let enabling = self.login == LoginItem::Off;
        tx.animated();
        tx.motion_curve(Curve::tween(0.13, Easing::ENTER));
        if self.owner.is_none() || rune::is_headless() {
            // Keep headless previews and gesture tests independent of real login items.
            self.login = if enabling {
                LoginItem::On
            } else {
                LoginItem::Off
            };
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let current = LoginItem::set(enabling);
            self.login = current;
            self.login_failed =
                current != LoginItem::NeedsApproval && (current == LoginItem::On) != enabling;
        }
    }

    fn review_login(&mut self) {
        #[cfg(target_os = "macos")]
        if self.owner.is_some() && !rune::is_headless() {
            LoginItem::review();
        }
    }

    fn apply(&mut self, tx: &mut Tx) {
        self.error = None;
        tx.animated();
        tx.motion_curve(Curve::tween(0.13, Easing::ENTER));
        if let Some(owner) = &self.owner {
            let prefs = self.prefs.clone();
            owner.update(move |state, _| state.change_preferences(prefs));
        }
    }

    fn choose_folder(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Choose a screenshot folder".into(),
            directory: self.prefs.save_folder(),
            ..Default::default()
        };
        tx.open_folder(options, |s: &mut Self, answer, tx: &mut Tx| match answer {
            Ok(Some(folder)) => {
                s.prefs.folder = Some(folder);
                s.apply(tx);
            }
            Ok(None) => {}
            Err(error) => s.error = Some(error.to_string()),
        });
    }
}

const SIZE: (f32, f32) = (440., 482.);
const TITLE: f32 = 44.;

pub fn attach(app: &mut App<State>, prefs: Preferences) -> AppHandle<Settings> {
    let spec = AppSpec::new("RuneShot Settings", SIZE, Settings::default, view);
    let window = WindowSpec::new("settings", spec)
        .state(Settings {
            owner: Some(app.handle()),
            prefs,
            ..Settings::default()
        })
        .options(
            WindowOptions::default()
                .visible(false)
                .resizable(false)
                .min_size(SIZE),
        )
        .titlebar(Titlebar::new(TITLE))
        .color_scheme(ColorScheme::Dark)
        .map_app(|app| {
            app.on_focus(|s, on, _| {
                if on {
                    s.refresh_login();
                }
            })
            .on_key_capture(|_, event, tx: &mut Tx| {
                match event.key {
                    Key::Escape | Key::Command('w') => tx.close_window(),
                    Key::Command('q') => tx.quit(),
                    _ => return false,
                }
                true
            })
        });
    app.window(window).0
}

fn label(value: impl Into<String>) -> El {
    text(value.into())
        .font(TextStyle::new(13., 520.))
        .color(color(0xf6f6f8))
}

fn note(value: impl Into<String>) -> El {
    text(value.into())
        .font(TextStyle::new(12., 420.))
        .color(color(ui::MUTED))
}

fn picker(selection: Corner) -> El {
    let mut display = el()
        .size(104., 62.)
        .radius(9.)
        .fill(color(ui::DARK))
        .border(1., color(0x51515b))
        .role("radiogroup")
        .label("Preview position");
    for corner in Corner::ALL {
        let selected = selection == corner;
        let x = if corner.left() { 2. } else { 52. };
        let y = if corner.top() { 2. } else { 31. };
        let mark = el()
            .size(21., 14.)
            .radius(3.5)
            .absolute(
                if corner.left() { 6. } else { 23. },
                if corner.top() { 6. } else { 9. },
            )
            .fill(color(if selected { ui::ACCENT } else { 0x484850 }));
        let mark = if selected {
            mark.center()
                .child(icon(&icons::CHECK, 12.).color(color(ui::DARK)))
        } else {
            mark
        };
        display = display.child(
            ui::button(corner.name(), corner.name())
                .role("radio")
                .checked(selected)
                .help(corner.name())
                .absolute(x, y)
                .size(50., 29.)
                .radius(6.)
                .on_press(move |s: &mut Settings, tx: &mut Tx| {
                    s.prefs.corner = corner;
                    s.apply(tx);
                })
                .child(mark),
        );
    }
    display
}

fn toggle(key: &str, description: &str, enabled: bool) -> El {
    ui::button(key, description)
        .size(42., 28.)
        .radius(14.)
        .role("switch")
        .checked(enabled)
        .child(
            el().size(38., 22.)
                .radius(11.)
                .fill(color(if enabled { ui::ACCENT } else { 0x53535b }))
                .child(
                    el().key("knob")
                        .size(18., 18.)
                        .radius(9.)
                        .fill(Color::WHITE)
                        .shadow(1., 3., Color::BLACK.alpha(0.22))
                        .absolute(if enabled { 18. } else { 2. }, 2.),
                ),
        )
}

fn login_row(s: &Settings) -> El {
    let (hint, control) = match s.login {
        _ if s.login_failed || s.login == LoginItem::NeedsApproval => (
            if s.login_failed {
                "Check RuneShot in Login Items."
            } else {
                "Approve RuneShot in Login Items."
            },
            ui::button("review-login", "Review Login Items")
                .size(84., 28.)
                .fill(color(0x42424b))
                .border(0.5, Color::WHITE.alpha(0.10))
                .child(label("Review…"))
                .on_press(Settings::review_login),
        ),
        LoginItem::Unavailable => (
            "Requires RuneShot.app on macOS 13 or later.",
            toggle("login", "Launch at login", false)
                .disabled(true)
                .opacity(0.5),
        ),
        _ => (
            "Start RuneShot in the menu bar.",
            toggle("login", "Launch at login", s.login == LoginItem::On)
                .on_press(Settings::set_login),
        ),
    };
    row()
        .h(66.)
        .w_full()
        .px(16.)
        .center_y()
        .child(
            col()
                .gap(4.)
                .child(label("Launch at login"))
                .child(note(hint)),
        )
        .child(spacer())
        .child(control)
}

fn history_row(days: u8) -> El {
    const CHOICES: [(&str, &str); 4] = [
        ("0", "Off"),
        ("1", "1 day"),
        ("7", "7 days"),
        ("30", "30 days"),
    ];
    let current = days.to_string();
    let title = CHOICES
        .iter()
        .find(|(id, _)| *id == current)
        .map_or("Off", |(_, label)| *label);
    row()
        .w_full()
        .h(74.)
        .px(16.)
        .center_y()
        .child(
            col()
                .gap(4.)
                .child(label("Local history"))
                .child(note("Last six captures · Off clears disk copies")),
        )
        .child(spacer())
        .child(
            ui::button("history-days", "History retention")
                .size(90., 30.)
                .fill(Color::WHITE.alpha(0.08))
                .help("Keep flattened PNGs on this Mac until they expire.")
                .child(label(title))
                .on_press(move |_: &mut Settings, tx: &mut Tx| {
                    tx.popup_menu(
                        rune::PopupMenu::picker(CHOICES, &current),
                        "history-days",
                        |s: &mut Settings, picked, tx: &mut Tx| {
                            if let Some(days) = picked.and_then(|id| id.parse().ok()) {
                                s.prefs.days = days;
                                s.apply(tx);
                            }
                        },
                    )
                }),
        )
}

fn view(s: &Settings, _: &mut Cx<Settings>) -> El {
    if s.shortcuts_open {
        return crate::shortcuts::view(s);
    }
    let prefs = &s.prefs;
    let section = |name, hint| col().gap(4.).child(label(name)).child(note(hint));
    let position = row()
        .w_full()
        .h(88.)
        .px(16.)
        .center_y()
        .child(section("Preview position", prefs.corner.name()))
        .child(spacer())
        .child(picker(prefs.corner));
    let switch = toggle("auto-dismiss", "Auto-dismiss previews", prefs.auto_dismiss).on_press(
        |s: &mut Settings, tx: &mut Tx| {
            s.prefs.auto_dismiss = !s.prefs.auto_dismiss;
            s.apply(tx);
        },
    );
    let timing = row()
        .h(66.)
        .w_full()
        .px(16.)
        .center_y()
        .child(section(
            "Auto-dismiss previews",
            if prefs.auto_dismiss {
                "After 12 seconds. Hover to pause."
            } else {
                "Previews stay open."
            },
        ))
        .child(spacer())
        .child(switch);
    let folder = prefs.folder_label();
    let mut actions = row().gap(5.).center_y();
    if prefs.folder.is_some() {
        actions = actions.child(
            ui::button("reset", "Reset save folder")
                .help("Use ~/Pictures/RuneShot")
                .size(30., 28.)
                .child(icon(&icons::UNDO, 14.).color(color(ui::MUTED)))
                .on_press(|s: &mut Settings, tx: &mut Tx| {
                    s.prefs.folder = None;
                    s.apply(tx);
                }),
        );
    }
    let change = ui::button("choose", "Choose save folder")
        .size(84., 28.)
        .fill(color(0x42424b))
        .border(0.5, Color::WHITE.alpha(0.10))
        .child(label("Change…"))
        .on_press(Settings::choose_folder);
    let path = if let Some(error) = &s.error {
        note(error).color(color(ui::ACCENT)).help(error.clone())
    } else {
        note(&folder).help(folder.clone())
    };
    let saving = row()
        .w_full()
        .h(72.)
        .px(16.)
        .center_y()
        .child(
            col().gap(5.).child(label("Save location")).child(
                row()
                    .gap(5.)
                    .center_y()
                    .child(icon(&icons::FOLDER, 14.).color(color(ui::MUTED)))
                    .child(path.w(208.).truncate_middle()),
            ),
        )
        .child(spacer())
        .child(actions.child(change));
    let line = || el().size(SIZE.0 - 72., 1.).fill(Color::WHITE.alpha(0.08));
    col()
        .w_full()
        .h_full()
        .fill(color(ui::PANEL))
        .px(20.)
        .child(
            row()
                .w_full()
                .h(TITLE)
                .center()
                .window_drag()
                .child(label("RuneShot Settings").font(TextStyle::new(13., 620.))),
        )
        .child(
            col()
                .w_full()
                .radius(13.)
                .fill(color(0x2b2b31))
                .border(0.5, Color::WHITE.alpha(0.09))
                .center()
                .child(position)
                .child(line())
                .child(timing)
                .child(line())
                .child(saving)
                .child(line())
                .child(login_row(s))
                .child(line())
                .child(history_row(prefs.days))
                .child(line())
                .child(
                    ui::button("shortcuts", "Keyboard shortcuts")
                        .w_full()
                        .h(42.)
                        .child(label("Keyboard shortcuts…"))
                        .on_press(|s: &mut Settings| s.shortcuts_open = true),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::click;
    use rune::{Env, FileDialogKind, Runtime};

    #[tear_pbt::test(runs = 12)]
    fn cancelling_dialogs_and_recording_leaves_other_preferences_alone(steps: [u8; 6]) {
        let mut rt = Runtime::new(Settings::default(), view, SIZE, Env::default());
        rt.frame(0.);
        let mut expected = Preferences::default();
        for step in steps {
            match step % 5 {
                0 => {
                    let corner = Corner::ALL[usize::from(step / 5) % 4];
                    click(&mut rt, corner.name());
                    expected.corner = corner;
                }
                1 => {
                    click(&mut rt, "auto-dismiss");
                    expected.auto_dismiss = !expected.auto_dismiss;
                }
                2 => {
                    click(&mut rt, "choose");
                    rt.resolve_file_dialog(None).unwrap();
                }
                3 => {
                    click(&mut rt, "history-days");
                    rt.resolve_popup(None).unwrap();
                }
                _ => {
                    let commands = &crate::shortcuts::COMMANDS;
                    let i = usize::from(step / 5) % commands.len();
                    click(&mut rt, "shortcuts");
                    click(&mut rt, commands[i].id);
                    assert_eq!(rt.state.recording, Some(i));
                    click(&mut rt, "done");
                    assert!(rt.state.recording.is_none());
                }
            }
            rt.frame(0.25);
            assert_eq!(rt.state.prefs, expected);
        }
    }

    #[test]
    fn retention_requires_an_explicit_choice_and_cancel_preserves_it() {
        let mut rt = Runtime::new(Settings::default(), view, SIZE, Env::default());
        rt.frame(0.);
        click(&mut rt, "history-days");
        assert_eq!(rt.state.prefs.days, 0);
        rt.resolve_popup(Some("7")).unwrap();
        rt.frame(0.02);
        click(&mut rt, "history-days");
        rt.resolve_popup(None).unwrap();
        assert_eq!(rt.state.prefs.days, 7);
        rt.frame(0.02);
        click(&mut rt, "history-days");
        rt.resolve_popup(Some("0")).unwrap();
        assert_eq!(rt.state.prefs.days, 0);
    }
    #[test]
    fn login_toggle_and_approval_do_not_change_capture_preferences() {
        let mut rt = Runtime::new(Settings::default(), view, SIZE, Env::default());
        rt.frame(0.);
        click(&mut rt, "login");
        assert_eq!(rt.state.login, LoginItem::On);
        click(&mut rt, "login");
        assert_eq!(rt.state.login, LoginItem::Off);
        rt.update(|s, _| s.login = LoginItem::NeedsApproval);
        rt.frame(0.3);
        assert!(rt.find("review-login").is_some());
        assert!(rt.find("login").is_none());
        click(&mut rt, "review-login");
        assert_eq!(rt.state.login, LoginItem::NeedsApproval);
        assert_eq!(rt.state.prefs, Preferences::default());
    }

    #[test]
    fn settings_cover_all_corners_and_the_idle_timer() {
        let mut rt = Runtime::new(Settings::default(), view, SIZE, Env::default());
        rt.frame(0.);
        assert_eq!(rt.state.prefs.corner, Corner::BottomLeft);
        for corner in [
            Corner::TopRight,
            Corner::BottomRight,
            Corner::TopLeft,
            Corner::BottomLeft,
        ] {
            click(&mut rt, corner.name());
            assert_eq!(rt.state.prefs.corner, corner);
        }
        click(&mut rt, "auto-dismiss");
        assert!(rt.state.prefs.auto_dismiss);
        click(&mut rt, "auto-dismiss");
        assert!(!rt.state.prefs.auto_dismiss);
    }

    #[test]
    fn changing_cancelling_and_resetting_the_save_folder() {
        let mut rt = Runtime::new(Settings::default(), view, SIZE, Env::default());
        rt.frame(0.);
        let default_path = rt.state.prefs.save_folder();
        assert_eq!(rt.state.prefs.folder_label(), "~/Pictures/RuneShot");
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("A folder with spaces and ä");
        std::fs::create_dir(&folder).unwrap();
        click(&mut rt, "choose");
        let (kind, options) = rt.file_dialog().unwrap();
        assert_eq!(kind, FileDialogKind::Folder);
        assert_eq!(options.directory, default_path);
        rt.resolve_file_dialog(Some(folder.clone())).unwrap();
        rt.frame(0.3);
        assert_eq!(rt.state.prefs.save_folder(), Some(folder.clone()));
        click(&mut rt, "choose");
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(0.3);
        assert_eq!(rt.state.prefs.save_folder(), Some(folder));
        click(&mut rt, "reset");
        assert_eq!(rt.state.prefs.save_folder(), default_path);
    }
}
