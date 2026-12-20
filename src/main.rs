#![forbid(unsafe_code)]
mod area;
mod backdrop;
mod brushes;
mod capture;
mod combine;
mod compare;
mod desktop;
mod document;
mod drag;
mod effects;
mod history;
mod icons;
mod label;
mod live_text;
mod ocr;
mod pin;
#[cfg(target_os = "macos")]
mod quick_look;
mod scroll;
mod selection;
mod sensitive;
mod settings;
mod shortcuts;
mod ui;
mod viewport;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use capture::Mode;
use desktop::Action;
use document::{COLORS, Document, Mark, Tool};
use rune::{
    App, AppHandle, AppSpec, ClipboardContent, ClipboardImage, ColorScheme, Drag,
    FileDialogOptions, Key, KeyEvent, OverlayHandle, Phase, Titlebar, Tx,
};
use settings::{Preferences, Settings};

const HISTORY: usize = 6;
const SAMPLE: &[u8] = include_bytes!("../assets/dusk.jpg");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Job {
    Capture,
    Import,
    Text,
    Save,
    Copy,
}

enum CardState {
    Hidden,
    Dismissed(u64),
    Changed,
    Rendering(u64),
    Ready(u64, rune::Pixels),
}

impl CardState {
    fn id(&self) -> Option<u64> {
        match self {
            Self::Ready(id, _) => Some(*id),
            _ => None,
        }
    }
}

struct Entry {
    area: Option<area::Area>,
    archive: Option<u128>,
    doc: Document,
    // A card keeps its identity as newer documents move this entry down the history.
    preview: CardState,
}

struct State {
    app: Option<AppHandle<Self>>,
    preview: Option<OverlayHandle<desktop::Preview>>,
    #[cfg(target_os = "macos")]
    look: Option<quick_look::QuickLook>,
    tray: Option<rune::Tray>,
    shortcuts: shortcuts::Bindings,
    preferences: Preferences,
    settings: Option<AppHandle<Settings>>,
    scrolling: Option<scroll::Session>,
    pins: pin::Pins,
    next_id: u64,
    previews_visible: bool,
    focused: bool,
    queued_exports: VecDeque<(u64, Action)>,
    dropped_files: drag::DroppedFiles,
    sample: Document,
    documents: Vec<Entry>,
    archive: Option<history::Archive>,
    index: usize,
    home: bool,
    delay: u64,
    last_area: Option<area::Area>,
    busy: Option<Job>,
    confirmation: Option<(Job, Instant)>,
    status: String,
    brushes: brushes::Brushes,
    tool: Tool,
    color: usize,
    weight: usize,
    pending: Option<Mark>,
    selection: selection::Selection,
    draft: Option<label::Draft>,
    backdrop: Option<backdrop::Style>,
    compare: Option<compare::Comparison>,
    reading: Option<live_text::Selection>,
    edit_generation: u64,
    viewport: viewport::Viewport,
    dropping: bool,
}

impl State {
    fn new() -> Self {
        Self::with_sample(Document::decode(SAMPLE, "Sample").expect("bundled sample"))
    }

    fn with_sample(sample: Document) -> Self {
        Self {
            app: None,
            preview: None,
            #[cfg(target_os = "macos")]
            look: None,
            tray: None,
            shortcuts: Default::default(),
            preferences: Preferences::default(),
            settings: None,
            scrolling: None,
            pins: pin::Pins::default(),
            next_id: 0,
            previews_visible: false,
            focused: false,
            queued_exports: VecDeque::new(),
            dropped_files: drag::DroppedFiles::default(),
            sample,
            archive: None,
            documents: vec![],
            index: 0,
            home: true,
            delay: 0,
            last_area: None,
            busy: None,
            confirmation: None,
            status: String::new(),
            brushes: Default::default(),
            tool: Tool::Arrow,
            color: 0,
            weight: 1,
            pending: None,
            selection: selection::Selection::default(),
            draft: None,
            backdrop: None,
            compare: None,
            reading: None,
            edit_generation: 0,
            viewport: Default::default(),
            dropping: false,
        }
    }

    fn show(&mut self, home: bool) {
        self.viewport = Default::default();
        self.home = home || self.documents.is_empty();
        self.confirmation = None;
        self.clear_selection();
        self.status.clear();
    }

    fn insert(&mut self, doc: Document) {
        self.push(doc, None);
    }

    fn push(&mut self, doc: Document, preview: Option<u64>) {
        let preview = preview.map_or(CardState::Hidden, |id| {
            CardState::Ready(id, doc.source.clone())
        });
        let archive = if preview.id().is_some() {
            self.archive.as_ref().map(|a| a.add(&doc))
        } else {
            None
        };
        self.documents.insert(
            0,
            Entry {
                area: None,
                doc,
                preview,
                archive,
            },
        );
        self.documents.truncate(HISTORY);
        self.index = 0;
        self.show(false);
        self.sync_previews();
    }

    fn switch(&mut self, delta: isize) {
        self.viewport = Default::default();
        self.confirmation = None;
        self.clear_selection();
        self.status.clear();
        self.index = self
            .index
            .saturating_add_signed(delta)
            .min(self.documents.len().saturating_sub(1));
    }

    fn current(&self) -> &Document {
        &self.documents[self.index].doc
    }

    fn edit(&mut self, f: fn(&mut Document)) {
        if self.home {
            return;
        }
        self.clear_selection();
        self.status.clear();
        self.modify(f);
    }

    fn modify(&mut self, f: impl FnOnce(&mut Document)) {
        let entry = &mut self.documents[self.index];
        let before = entry.doc.undo_depth();
        let old = entry.doc.frame();
        f(&mut entry.doc);
        if old != entry.doc.frame() {
            self.viewport = Default::default()
        }
        if entry.doc.undo_depth() != before {
            self.edit_generation = self.edit_generation.wrapping_add(1);
            self.reading = None;
            if let (Some(a), Some(key)) = (&self.archive, entry.archive) {
                a.update(key, &entry.doc);
            }
            let visible = entry.preview.id().is_some();
            entry.preview = CardState::Changed;
            if visible {
                self.sync_previews();
            }
        }
    }

    fn select_tool(&mut self, tool: Tool) {
        self.clear_selection();
        self.status.clear();
        self.use_brush(tool);
    }

    fn drag(&mut self, d: &mut Drag, tx: &mut Tx) {
        if self.home {
            return;
        }
        let frame = self.current().frame();
        let p = frame.at(d.x, d.y, d.w, d.h);
        if d.cancelled() {
            self.clear_selection();
            return;
        }
        if self.draft.is_some() {
            if d.phase == Phase::Down {
                self.finish_label()
            }
            return;
        }
        if self.adjust_region(d, tx) {
            return;
        }
        if d.phase == Phase::Down {
            self.status.clear();
            let scale = frame.w as f32 / d.w;
            if self.tool == Tool::Text {
                let m = Mark::start(
                    Tool::Text,
                    COLORS[self.color].1,
                    ([22., 30., 44.][self.weight] * scale)
                        .round()
                        .clamp(8., 512.),
                    p.map(f32::round),
                );
                self.begin_label(m, None, tx);
                return;
            }
            let width = if self.tool == Tool::Pixelate {
                (12. * scale).max(8.)
            } else {
                ([2., 4., 7.][self.weight] * scale).max(1.)
            };
            let mut m = Mark::start(self.tool, COLORS[self.color].1, width, p);
            if self.tool == Tool::Number {
                m.width = ([24., 32., 44.][self.weight] * scale)
                    .round()
                    .clamp(8., 512.);
                m.number(
                    self.current()
                        .edits
                        .iter()
                        .filter(|m| m.tool == Tool::Number)
                        .count()
                        + 1,
                );
                m.points[0] = [
                    (p[0] - m.width / 2.).round().clamp(
                        frame.x as f32,
                        (frame.right() as f32 - m.width).max(frame.x as f32),
                    ),
                    (p[1] - m.width / 2.).round().clamp(
                        frame.y as f32,
                        (frame.bottom() as f32 - m.width).max(frame.y as f32),
                    ),
                ];
            }
            self.pending = Some(m);
        } else if let Some(mark) = &mut self.pending {
            mark.extend(p);
            if d.phase == Phase::Up {
                let mark = self.pending.take().unwrap();
                if mark.valid() {
                    if mark.tool.region() {
                        self.selection.active = Some(self.current().edits.len());
                    }
                    self.modify(|doc| doc.commit(mark));
                }
            }
        }
    }

    #[cfg(any(test, debug_assertions))]
    fn simulate_capture(&mut self, doc: Document) {
        let png = doc.png().expect("encode sample capture");
        self.captured(capture::Shot { doc, png });
    }

    fn captured(&mut self, capture::Shot { doc, png }: capture::Shot) {
        let available = self
            .preview
            .as_ref()
            .is_none_or(|p| p.availability() != rune::Availability::Unavailable);
        if !available || self.app.as_ref().is_some_and(|app| app.is_visible()) {
            self.insert(doc);
            if let Some(app) = &self.app {
                app.open();
            }
            return;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.push(doc, Some(id));
        if let Some(panel) = &self.preview {
            panel.update(move |stack, _| stack.attach_png(id, png));
        }
    }

    fn pending_returns(&mut self) -> Vec<(u64, Document)> {
        let mut jobs = Vec::new();
        for entry in &mut self.documents {
            if matches!(entry.preview, CardState::Changed) {
                self.next_id += 1;
                entry.preview = CardState::Rendering(self.next_id);
                jobs.push((self.next_id, entry.doc.snapshot()));
            }
        }
        jobs
    }

    fn return_edits(&mut self) {
        let Some(app) = self.app.clone() else { return };
        let jobs = self.pending_returns();
        if jobs.is_empty() {
            return;
        }
        thread::spawn(move || {
            for (id, doc) in jobs {
                let rendered = doc.preview_image();
                app.update(move |s, _| s.finish_return(id, rendered));
            }
        });
    }

    fn finish_return(&mut self, id: u64, result: Result<(rune::Pixels, Vec<u8>), String>) {
        // An edit, dismissal or eviction while encoding invalidates this exact render.
        let Some(entry) = self
            .documents
            .iter_mut()
            .find(|e| matches!(e.preview, CardState::Rendering(token) if token == id))
        else {
            return;
        };
        match result {
            Ok((image, png)) => {
                entry.preview = CardState::Ready(id, image);
                self.sync_previews();
                if let Some(panel) = &self.preview {
                    panel.update(move |stack, _| stack.attach_png(id, png));
                }
            }
            Err(error) => {
                entry.preview = CardState::Changed;
                self.status = error;
                if let Some(app) = &self.app {
                    app.open();
                }
            }
        }
    }

    fn update_menu(&self) {
        if let Some(tray) = &self.tray {
            let has_cards = self
                .documents
                .iter()
                .any(|entry| entry.preview.id().is_some());
            tray.set_menu(desktop::menu(
                &self.shortcuts,
                self.preferences.auto_dismiss,
                has_cards,
                self.last_area.is_some(),
            ));
        }
    }

    fn open_settings(&self) {
        if let Some(window) = &self.settings {
            window.open();
        }
    }

    fn change_preferences(&mut self, prefs: Preferences) {
        if self.preferences != prefs {
            prefs.store();
            if let Some(window) = &self.settings {
                let current = prefs.clone();
                window.update(move |s, _| s.prefs = current);
            }
            self.apply_preferences(prefs);
        }
    }

    fn apply_preferences(&mut self, prefs: Preferences) {
        if let Some(panel) = &self.preview {
            let corner = prefs.corner;
            let timed = prefs.auto_dismiss;
            let folder = prefs.folder_label();
            if self.preferences.corner != corner {
                panel.set_placement(Some(corner.placement()));
            }
            panel.update(move |stack, tx| {
                stack.corner = corner;
                stack.save_folder = folder;
                if stack.auto_dismiss != timed {
                    stack.set_auto_dismiss(timed, tx);
                }
            });
        }
        if self.preferences.days != prefs.days && !rune::is_headless() {
            self.configure_history(prefs.days)
        }
        self.preferences = prefs;
        self.update_menu();
    }

    fn sync_previews(&mut self) {
        self.update_menu();
        let Some(panel) = &self.preview else { return };
        let images = self
            .documents
            .iter()
            .filter_map(|entry| match &entry.preview {
                CardState::Ready(id, pixels) => Some((*id, pixels.clone())),
                _ => None,
            })
            .collect();
        panel.update(move |stack, tx| stack.sync(images, tx));
        self.update_visibility();
    }

    // Hide the native panel for capture and editing without losing the cards.
    fn update_visibility(&mut self) {
        let has_cards = self
            .documents
            .iter()
            .any(|entry| entry.preview.id().is_some());
        let visible = has_cards && !self.focused && self.busy != Some(Job::Capture);
        #[cfg(target_os = "macos")]
        self.sync_look(visible);
        let Some(panel) = &self.preview else { return };
        if visible == self.previews_visible {
            return;
        }
        self.previews_visible = visible;
        if visible {
            panel.update(|stack, tx| stack.resume(tx));
            panel.fade_in(Duration::from_millis(115));
        } else if has_cards {
            panel.hide();
        } else {
            panel.fade_out(Duration::from_millis(155));
        }
    }

    fn retire_preview(&mut self, index: usize) {
        if self.documents[index].preview.id().is_some() {
            self.next_id += 1;
            self.documents[index].preview = CardState::Dismissed(self.next_id);
            self.sync_previews();
        }
    }

    fn restore_last(&mut self) {
        if let Some((_, entry)) = self
            .documents
            .iter_mut()
            .filter_map(|e| match e.preview {
                CardState::Dismissed(order) => Some((order, e)),
                _ => None,
            })
            .max_by_key(|(order, _)| *order)
        {
            entry.preview = CardState::Changed;
            self.return_edits();
        }
    }

    fn dismiss_all(&mut self) {
        for entry in self.documents.iter_mut().rev() {
            if matches!(
                entry.preview,
                CardState::Ready(..) | CardState::Rendering(_)
            ) {
                self.next_id += 1;
                entry.preview = CardState::Dismissed(self.next_id);
            }
        }
        self.sync_previews();
    }

    fn preview_index(&self, id: u64) -> Option<usize> {
        self.documents
            .iter()
            .position(|entry| entry.preview.id() == Some(id))
    }

    fn preview_dropped(&mut self, id: u64, file: Option<tempfile::TempDir>, tx: &mut Tx) {
        if let Some(dir) = file {
            self.dropped_files.retain(dir, tx);
        }
        self.preview_action(id, Action::Dismiss);
    }

    fn preview_action(&mut self, id: u64, action: Action) {
        let Some(index) = self.preview_index(id) else {
            return;
        };
        match action {
            Action::Dismiss => self.retire_preview(index),
            Action::Edit => {
                self.retire_preview(index);
                self.index = index;
                self.show(false);
                if let Some(window) = &self.app {
                    window.open();
                }
            }
            Action::Copy | Action::Text | Action::Save => {
                // Serialize clipboard writes in click order, even for large screenshots.
                if matches!(self.busy, Some(Job::Copy | Job::Text | Job::Save)) {
                    self.queued_exports.push_back((id, action));
                } else if self.busy.is_some() {
                    self.reset_card(id);
                } else {
                    let doc = self.documents[index].doc.snapshot();
                    if action == Action::Copy {
                        self.copy_document(doc, Some(id));
                    } else if action == Action::Text {
                        self.recognize_text(doc, Some(id), false);
                    } else {
                        self.quick_save(doc, id);
                    }
                }
            }
        }
    }

    fn reset_card(&self, id: u64) {
        if let Some(p) = &self.preview {
            p.update(move |stack, tx| stack.reset(id, tx));
        }
    }

    fn repeat_area(&mut self) {
        let previous = self.last_area.and_then(|a| a.resolve(&area::screens()));
        self.capture(previous.map_or(Mode::Area, Mode::Region));
    }

    fn capture(&mut self, mode: Mode) {
        if self.busy.is_some() || rune::is_headless() {
            return;
        }
        let Some(app) = self.app.clone() else {
            return;
        };
        let visible = app.is_visible();
        let settings_visible = self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.is_visible());
        let settle = self.pins.hide() || visible || settings_visible || self.previews_visible;
        if let Some(settings) = &self.settings
            && settings_visible
        {
            settings.hide();
        }
        self.busy = Some(Job::Capture);
        self.update_visibility();
        if visible {
            self.focused = false;
            app.hide();
        }
        let screens = area::screens();
        let delay = self.delay;
        thread::spawn(move || {
            // Let the compositor remove the editor and menu before capturing.
            thread::sleep(
                Duration::from_millis(if settle { 140 } else { 0 }) + Duration::from_secs(delay),
            );
            let mut selected = None;
            let result = if matches!(mode, Mode::Area | Mode::Precision | Mode::Text)
                && !screens.is_empty()
            {
                area::freeze(&screens).and_then(|frozen| {
                    let area = area::pick(&app, &screens, &frozen, mode == Mode::Precision)?;
                    let Some(area) = area else { return Ok(None) };
                    selected = Some(area);
                    if let Some(image) = area.display_index(&screens).and_then(|i| frozen.get(i)) {
                        area.crop(image, mode.name()).map(Some)
                    } else {
                        capture::capture(Mode::Region(area))
                    }
                })
            } else {
                capture::capture(mode)
            };
            app.update(move |s, _| {
                s.pins.restore();
                s.busy = None;
                let window = s.app.as_ref().unwrap().clone();
                match result {
                    Ok(Some(shot)) => {
                        if matches!(mode, Mode::Area | Mode::Precision) {
                            s.last_area = selected;
                        }
                        s.captured(shot);
                        s.documents[0].area = if let Mode::Region(a) = mode {
                            Some(a)
                        } else {
                            selected
                        };
                        if mode == Mode::Text {
                            if let (Some(panel), Some(id)) =
                                (&s.preview, s.documents[0].preview.id())
                            {
                                panel.update(move |stack, tx| stack.dispatch(id, Action::Text, tx));
                            } else {
                                s.copy_text();
                            }
                        }
                    }
                    Ok(None) => {
                        s.status = "Capture cancelled".into();
                        if visible {
                            window.open();
                        }
                        if let Some(settings) = &s.settings
                            && settings_visible
                        {
                            settings.open();
                        }
                    }
                    Err(e) => {
                        s.status = e;
                        window.open();
                    }
                }
                s.update_visibility();
            });
        });
    }

    fn import(&mut self, load: impl FnOnce() -> Result<Document, String> + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        let Some(app) = self.app.clone() else {
            return;
        };
        self.busy = Some(Job::Import);
        thread::spawn(move || {
            let result = load();
            app.update(move |s, _| {
                s.busy = None;
                match result {
                    Ok(doc) => s.insert(doc),
                    Err(e) => s.status = e,
                }
            });
        });
    }

    fn load_path(&mut self, path: PathBuf) {
        self.import(move || capture::load(&path, "Image"));
    }

    fn open(&mut self, tx: &mut Tx) {
        if self.busy.is_some() {
            return;
        }
        tx.open_file(
            FileDialogOptions::default().filter("Images", &["png", "jpg", "jpeg"]),
            |s: &mut Self, res, _| match res {
                Ok(Some(path)) => s.load_path(path),
                Ok(None) => {}
                Err(e) => s.status = e.to_string(),
            },
        );
    }

    fn paste(&mut self, tx: &mut Tx) {
        tx.read_clipboard(|s: &mut Self, content, _| {
            if let Some(img) = content.image().cloned() {
                s.import(move || Document::decode(img.png(), "Clipboard"));
            } else if let Some(path) = content.files().first() {
                s.load_path(path.clone());
            } else {
                s.status = "No image on the clipboard.".into();
            }
        });
    }

    /// Commit the visible text before taking a snapshot for export or OCR.
    /// A failed layout leaves the draft editable and blocks the export.
    fn ready_to_export(&mut self) -> bool {
        if self.home || self.busy.is_some() || self.pending.is_some() {
            return false;
        }
        self.finish_label();
        self.draft.is_none()
    }

    fn accepts_overlay(&self, generation: u64) -> bool {
        !self.home
            && self.edit_generation == generation
            && self.pending.is_none()
            && self.draft.is_none()
            && self.selection.adjusting.is_none()
    }

    fn save(&mut self, tx: &mut Tx) {
        if !self.ready_to_export() {
            return;
        }
        let doc = self.current().snapshot();
        let options = FileDialogOptions {
            title: "Save screenshot".into(),
            directory: self.preferences.save_folder(),
            file_name: Some(Document::filename()),
            ..Default::default()
        }
        .filter("PNG image", &["png"]);
        tx.save_file(options, move |s: &mut Self, result, _| match result {
            Ok(Some(path)) => {
                let Some(app) = s.app.clone() else {
                    return;
                };
                s.busy = Some(Job::Save);
                thread::spawn(move || {
                    let result = doc.save(&path).map_err(|e| format!("Save failed — {e}"));
                    app.update(move |s, tx| s.exported(result, None, tx));
                });
            }
            Ok(None) => {}
            Err(e) => s.status = e.to_string(),
        });
    }

    fn quick_save(&mut self, doc: Document, id: u64) {
        let Some(app) = self.app.clone() else {
            return;
        };
        self.busy = Some(Job::Save);
        let folder = self.preferences.save_folder();
        thread::spawn(move || {
            let result = folder
                .ok_or_else(|| "Choose a save folder in Settings.".to_owned())
                .and_then(|folder| doc.save_unique(&folder, &Document::filename()))
                .map(|_| ())
                .map_err(|e| format!("Save failed — {e}"));
            app.update(move |s, tx| s.exported(result, Some(id), tx));
        });
    }

    fn copy(&mut self) {
        if !self.ready_to_export() {
            return;
        }
        self.copy_document(self.current().snapshot(), None);
    }

    fn copy_text(&mut self) {
        if !self.ready_to_export() {
            return;
        }
        self.recognize_text(self.current().snapshot(), None, false);
    }

    fn copy_markdown(&mut self, tx: &mut Tx) {
        if !self.ready_to_export() {
            return;
        }
        if let Some(r) = &self.reading
            && !r.text().is_empty()
        {
            self.busy = Some(Job::Text);
            self.text_recognized(Ok(ocr::markdown(&r.text())), None, tx);
        } else {
            self.recognize_text(self.current().snapshot(), None, true)
        }
    }
    fn recognize_text(&mut self, doc: Document, origin: Option<u64>, markdown: bool) {
        let Some(app) = self.app.clone() else { return };
        self.busy = Some(Job::Text);
        self.status.clear();
        thread::spawn(move || {
            // Use the flattened export so cropped or blacked-out content never reaches OCR.
            let result = doc
                .png()
                .and_then(|png| ocr::recognize(&png))
                .map(|t| if markdown { ocr::markdown(&t) } else { t });
            app.update(move |s, tx| s.text_recognized(result, origin, tx));
        });
    }

    fn text_recognized(
        &mut self,
        result: Result<String, String>,
        origin: Option<u64>,
        tx: &mut Tx,
    ) {
        // The user can dismiss a preview while Vision is still initializing.
        if origin.is_some_and(|id| self.preview_index(id).is_none()) {
            self.busy = None;
            self.run_next_export();
            return;
        }
        match result {
            Ok(text) => tx.copy_then(text, move |s: &mut Self, res, tx| {
                s.exported(res.map_err(|e| e.to_string()), origin, tx);
            }),
            Err(e) => self.exported(Err(e), origin, tx),
        }
    }

    fn copy_document(&mut self, doc: Document, origin: Option<u64>) {
        let Some(app) = self.app.clone() else {
            return;
        };
        self.busy = Some(Job::Copy);
        thread::spawn(move || {
            let result = doc.png().and_then(|bytes| {
                ClipboardImage::from_png(bytes)
                    .ok_or("Image exceeds the clipboard limit. Save a PNG instead.".into())
            });
            app.update(move |s, tx| match result {
                Ok(image) => tx.copy_rich_then(
                    ClipboardContent::default().with_image(image),
                    move |s: &mut Self, res, tx| {
                        s.exported(res.map(|_| ()).map_err(|e| e.to_string()), origin, tx);
                    },
                ),
                Err(e) => s.exported(Err(e), origin, tx),
            });
        });
    }

    fn exported(&mut self, result: Result<(), String>, origin: Option<u64>, tx: &mut Tx) {
        let Some(job) = self.busy.take() else { return };
        if let Err(message) = result {
            if let Some(id) = origin
                && job == Job::Text
                && message == ocr::EMPTY
            {
                if let Some(panel) = &self.preview {
                    panel.update(move |stack, tx| stack.no_text(id, tx));
                }
            } else {
                if let Some(id) = origin {
                    self.reset_card(id);
                    if let Some(index) = self.preview_index(id) {
                        self.index = index;
                        self.show(false);
                    }
                }
                self.confirmation = None;
                self.status = message;
                if let Some(app) = &self.app {
                    app.open();
                }
            }
        } else if let Some(id) = origin {
            if let Some(panel) = &self.preview {
                let message = match job {
                    Job::Text => "Text copied",
                    Job::Copy => "Copied",
                    _ => "Saved",
                };
                panel.update(move |stack, tx| stack.confirm(id, message, tx));
            }
        } else if !self.home {
            self.status.clear();
            let duration = Duration::from_millis(1200);
            self.confirmation = Some((job, Instant::now() + duration));
            tx.animated();
            tx.wake_after(duration);
        }

        self.run_next_export();
    }

    fn run_next_export(&mut self) {
        while self.busy.is_none() {
            let Some((id, action)) = self.queued_exports.pop_front() else {
                break;
            };
            self.preview_action(id, action);
        }
    }

    fn poll(&mut self, _: f64, tx: &mut Tx) -> bool {
        if self.viewport.poll(tx) {
            return true;
        }
        self.dropped_files.poll(Instant::now(), tx);
        let Some((_, until)) = self.confirmation else {
            return false;
        };
        let remaining = until.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            tx.wake_after(remaining);
            return false;
        }
        self.confirmation = None;
        tx.animated();
        true
    }
}

fn keys(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.draft.is_some() {
        match event.key {
            Key::Enter => s.finish_label(),
            Key::Command('s') => s.save(tx),
            Key::Escape => s.clear_selection(),
            _ => return false,
        }
        return true;
    }
    if s.backdrop.is_some() {
        match event.key {
            Key::Enter => s.apply_style(),
            Key::Escape => s.backdrop = None,
            Key::Command('q') => tx.quit(),
            Key::Command('w') => tx.close_window(),
            _ => {}
        }
        return true;
    }
    if !s.home && matches!(&event.key,Key::Text(t) if t.eq_ignore_ascii_case("d")) {
        s.begin_style();
        return true;
    }
    if !s.home && matches!(&event.key,Key::Text(t) if t.eq_ignore_ascii_case("v")) {
        s.compare_previous();
        return true;
    }
    if s.compare.is_some() && event.key == Key::Escape {
        s.clear_selection();
        s.status.clear();
        return true;
    }
    if s.reading.is_some() && s.reading_key(&event.key, tx) {
        return true;
    }
    match &event.key {
        Key::Text(t) if !s.home && t.eq_ignore_ascii_case("l") => s.read_words(),
        Key::Command('q') => tx.quit(),
        Key::Command('w') => tx.close_window(),
        Key::Command(',') => s.open_settings(),
        Key::Command('n') => s.show(true),
        Key::Command('o') => s.open(tx),
        Key::Command('v') => s.paste(tx),
        Key::Command('s') if !s.home => s.save(tx),
        Key::Command('m') if !s.home && event.mods.shift => s.copy_markdown(tx),
        Key::Command('c') if !s.home && event.mods.shift => s.copy_text(),
        Key::Command('c') if !s.home => s.copy(),
        Key::Command('z') if !s.home => s.edit(if event.mods.shift {
            Document::redo
        } else {
            Document::undo
        }),
        Key::Escape if s.pending.is_some() || s.selection.active.is_some() => s.clear_selection(),
        Key::Backspace | Key::Delete if s.selection.active.is_some() => s.remove_selection(),
        Key::Left | Key::Right | Key::Up | Key::Down
            if s.selection.active.is_some() && s.pending.is_none() =>
        {
            let d = if event.mods.shift { 10. } else { 1. };
            s.nudge(match event.key {
                Key::Left => [-d, 0.],
                Key::Right => [d, 0.],
                Key::Up => [0., -d],
                _ => [0., d],
            });
        }
        Key::Escape if !s.home => s.show(true),
        Key::Left if !s.home => s.switch(1),
        Key::Right if !s.home => s.switch(-1),
        Key::Text(t) if !s.home => {
            let Some(tool) = Tool::ALL
                .into_iter()
                .find(|tool| tool.shortcut().eq_ignore_ascii_case(t))
            else {
                return false;
            };
            s.select_tool(tool);
        }
        _ => return false,
    }
    true
}

fn main() {
    let spec = AppSpec {
        min_size: Some((760., 480.)),
        poll: Some(State::poll),
        scenes: &[("editor", |s: &mut State| s.insert(s.sample.clone()))],
        ..AppSpec::new("RuneShot", (880., 580.), State::new, ui::view)
    };
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--check-picker") {
        area::check_picker(App::new(spec));
        return;
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--check-shortcuts") {
        shortcuts::check(App::new(spec));
        return;
    }
    let mut app = App::new(spec)
        .prewarm_effects(rune::PrewarmEffects::BACKDROP_BLUR)
        .titlebar(Titlebar::new(ui::TITLE))
        .color_scheme(ColorScheme::Dark)
        .on_key_capture(keys)
        .on_quit(|s, _| {
            s.archive.take();
            s.dropped_files = drag::DroppedFiles::default()
        })
        .on_focus(|s, on, _| {
            s.focused = on;
            s.update_visibility();
        })
        .on_close(|s, _| {
            s.focused = false;
            s.return_edits();
            s.update_visibility();
        });
    let display_owner = app.handle();
    app = app.on_displays(move |_, _| {
        display_owner.update(|s, _| {
            s.last_area = s.last_area.and_then(|a| a.resolve(&area::screens()));
            s.update_menu();
        });
    });
    let prefs = if rune::is_headless() {
        Preferences::default()
    } else {
        Preferences::load()
    };
    let settings = settings::attach(&mut app, prefs.clone());
    let tray = (!rune::is_headless())
        .then(|| desktop::tray(app.handle(), prefs.auto_dismiss))
        .flatten();
    if tray.is_some() {
        app = app.windowless().accessory();
    }
    let preview = desktop::overlay(&mut app);
    #[cfg(target_os = "macos")]
    let look = quick_look::QuickLook::attach(&mut app);
    let handle = app.handle();
    app.handle().update(move |s, _| {
        if !rune::is_headless() {
            s.load_brushes();
            s.install_shortcuts(&handle);
        }
        s.app = Some(handle);
        s.preview = Some(preview);
        #[cfg(target_os = "macos")]
        {
            s.look = Some(quick_look::QuickLook::new(look));
        }
        s.tray = tray;
        s.settings = Some(settings);
        s.sync_bindings(None);
        s.apply_preferences(prefs);
        #[cfg(debug_assertions)]
        if std::env::args().any(|arg| arg == "--preview-sample") {
            s.simulate_capture(s.sample.clone());
            if let Some(preview) = s.preview.clone() {
                preview.clone().after_hidden(move |_, _| {
                    eprintln!("{}", preview.surface_stats().summary());
                });
            }
        }
    });
    app.run();
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tear;
