use super::*;
use rune::{Env, FileDialogKind, Runtime};

pub(crate) const PNG: &[u8] = include_bytes!("../assets/AppIcon.png");

fn mark(tool: Tool, a: [f32; 2], b: [f32; 2]) -> Mark {
    let mut m = Mark::start(tool, 0xff0000, 4., a);
    m.extend(b);
    m
}

fn fixture() -> Document {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_fn(80, 60, |x, y| image::Rgba([x as u8, y as u8, 199, 177]));
    img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    Document::decode(bytes.get_ref(), "Test").unwrap()
}

#[test]
fn reverse_crop_redact_and_save_flatten_at_source_resolution() {
    let mut doc = fixture();
    doc.commit(mark(Tool::Redact, [18.1, 14.2], [11.5, 9.3]));
    doc.commit(mark(Tool::Crop, [51., 36.], [10., 8.]));
    doc.commit(mark(Tool::Crop, [11., 9.], [28., 25.]));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("saved.png");
    doc.save(&path).unwrap();
    let pixels = image::open(path).unwrap().into_rgba8();
    assert_eq!(pixels.dimensions(), (17, 16));
    for x in 0..8 {
        for y in 0..6 {
            assert_eq!(pixels[(x, y)].0, [0, 0, 0, 255]);
        }
    }
    assert_eq!(pixels[(8, 5)].0, [19, 14, 199, 177]);
    doc.undo();
    assert_eq!(doc.frame().w, 41);
    doc.undo();
    assert_eq!(doc.frame().w, 80);
    doc.undo();
    assert_eq!(doc.render().unwrap()[(12, 10)].0, [12, 10, 199, 177]);
    doc.redo();
    assert_eq!(doc.render().unwrap()[(12, 10)].0, [0, 0, 0, 255]);
    assert!(doc.can_redo());
    doc.commit(mark(Tool::Box, [21., 22.], [54., 42.]));
    assert!(!doc.can_redo());
}

#[test]
fn strokes_and_highlight_are_in_the_export() {
    let mut doc = fixture();
    for tool in [
        Tool::Arrow,
        Tool::Box,
        Tool::Oval,
        Tool::Pen,
        Tool::Highlight,
    ] {
        doc.commit(mark(tool, [10., 10.], [70., 50.]));
        let output = doc.render().unwrap();
        let p = match tool {
            Tool::Box | Tool::Oval => output[(40, 10)],
            _ => output[(40, 30)],
        };
        if tool == Tool::Highlight {
            assert!(p[0] > 40 && p[0] < 255 && p[2] > 0);
        } else {
            assert_eq!(p.0, [255, 0, 0, 255], "{tool:?}");
        }
        doc.undo();
    }
}

#[test]
fn invalid_inputs_and_empty_selections_do_not_break_editing() {
    assert!(Document::decode(&[0; 32], "Bad").is_err());
    let mut doc = fixture();
    doc.commit(mark(Tool::Crop, [2., 3.], [2., 9.]));
    doc.commit(mark(Tool::Arrow, [4., 4.], [4., 4.]));
    assert!(doc.edits.is_empty());
    assert_eq!(doc.frame().at(100., -1., 30., 20.), [80., 0.]);
}

fn runtime() -> Runtime<State> {
    let mut rt = Runtime::new(State::new(), ui::view, (880., 580.), Env::default());
    rt.on_key = Some(keys);
    rt.frame(0.);
    rt
}

pub(crate) fn click<S: 'static>(rt: &mut Runtime<S>, name: &str) {
    let (x, y) = rt.find(name).unwrap_or_else(|| panic!("missing {name}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.02);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn editor_menu_disables_unmatched_comparisons_and_opens_backgrounds() {
    let mut rt = runtime();
    click(&mut rt, "try");
    let (x, y) = rt.find("paper").unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.02);
    assert!(rt.popup_menu().is_some());
    assert!(rt.resolve_popup(Some("compare")).is_err());
    rt.resolve_popup(Some("style")).unwrap();
    assert!(rt.state.backdrop.is_some());
    assert!(!rt.state.current().can_undo());
}

#[test]
fn single_image_feedback_keeps_the_canvas_in_place() {
    let mut rt = runtime();
    click(&mut rt, "try");
    let center = rt.find("paper").unwrap();
    rt.update(|s, _| s.status = "PNG saved".into());
    rt.frame(0.02);
    assert_eq!(rt.find("paper").unwrap(), center);
}

fn start_drag(rt: &mut Runtime<State>, id: &str) -> (f32, f32) {
    let (x, y) = rt.find(id).unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.02);
    rt.pointer_move(x + 90., y + 40.);
    rt.frame(0.02);
    (x + 90., y + 40.)
}

#[test]
fn rune_gestures_crop_copy_dimensions_undo_and_save_dialog() {
    let mut rt = runtime();
    click(&mut rt, "delay-3");
    assert_eq!(rt.state.delay, 3);
    click(&mut rt, "try");
    assert_eq!(rt.state.documents.len(), 1);
    assert!(!rt.state.home);
    click(&mut rt, "Crop");
    let (x, y) = start_drag(&mut rt, "paper");
    let selection = rt.state.pending.as_ref().unwrap().bounds();
    let width = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("paper"))
        .unwrap()
        .rect[2];
    assert!((selection.w as f32 - 90. * 1920. / width).abs() <= 2.);
    assert_eq!(selection.x, 960);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert_eq!(rt.state.current().frame(), selection);
    rt.set_viewport((760., 480.), 2.);
    rt.frame(0.02);
    click(&mut rt, "Redact");
    let (x, y) = start_drag(&mut rt, "paper");
    rt.pointer_up(x, y);
    rt.frame(0.02);
    let output = rt.state.current().render().unwrap();
    assert_eq!(output.dimensions(), (selection.w, selection.h));
    assert_eq!(
        output[(selection.w / 2 + 1, selection.h / 2 + 1)].0,
        [0, 0, 0, 255]
    );
    click(&mut rt, "Undo");
    click(&mut rt, "Undo");
    assert!(rt.state.current().edits.is_empty());
    click(&mut rt, "Redo");
    assert_eq!(rt.state.current().frame(), selection);
    click(&mut rt, "save");
    assert_eq!(rt.file_dialog().unwrap().0, FileDialogKind::Save);
}

#[test]
fn sample_drag_editor_cancellation_and_recent_navigation() {
    let mut rt = runtime();
    let (x, y) = start_drag(&mut rt, "sample");
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert!(rt.state.current().frame().w < 300);
    click(&mut rt, "Pen");
    start_drag(&mut rt, "paper");
    rt.cancel_pointer();
    rt.frame(0.02);
    assert!(rt.state.pending.is_none());
    assert_eq!(rt.state.current().edits.len(), 1);
    click(&mut rt, "new");
    click(&mut rt, "try");
    click(&mut rt, "Older capture");
    assert_eq!(rt.state.index, 1);
    assert_eq!(rt.state.current().edits.len(), 1);
    click(&mut rt, "Newer capture");
    assert_eq!(rt.state.index, 0);
    click(&mut rt, "new");
    click(&mut rt, "recent");
    assert!(!rt.state.home);
}

#[test]
fn quick_save_creates_folder_without_clobbering_files() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("Pictures/RuneShot");
    let doc = fixture();
    let first = doc.save_unique(&folder, "Shot.png").unwrap();
    std::fs::write(&first, b"existing").unwrap();
    let next = doc.save_unique(&folder, "Shot.png").unwrap();
    assert_eq!(next, folder.join("Shot (2).png"));
    assert_eq!(std::fs::read(first).unwrap(), b"existing");
    assert_eq!(
        image::open(next).unwrap().into_rgba8(),
        doc.render().unwrap()
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
}

fn preview_ids(s: &State) -> Vec<u64> {
    s.documents
        .iter()
        .filter_map(|entry| entry.preview.id())
        .collect()
}

#[test]
fn accepted_drop_keeps_the_file_for_delayed_reads_and_retires_only_its_card() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.simulate_capture(fixture());
        s.simulate_capture(fixture());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drop.png");
        let png = s.documents[1].doc.png().unwrap();
        std::fs::write(&path, &png).unwrap();
        s.preview_dropped(1, Some(dir), tx);
        assert_eq!(preview_ids(s), [2]);
        assert_eq!(s.documents.len(), 2);
        assert_eq!(s.index, 0);
        let now = Instant::now();
        s.dropped_files.poll(now + Duration::from_secs(30), tx);
        assert_eq!(std::fs::read(&path).unwrap(), png);
        s.dropped_files.poll(now + Duration::from_secs(601), tx);
        assert!(!path.exists());
        s.preview_dropped(1, None, tx);
        assert_eq!(preview_ids(s), [2]);
    });
}

#[test]
fn older_previews_select_their_own_document_and_dismiss_independently() {
    let mut s = State::new();
    s.simulate_capture(fixture());
    s.simulate_capture(s.sample.clone());
    s.simulate_capture(fixture());
    assert_eq!(preview_ids(&s), [3, 2, 1]);
    s.preview_action(1, Action::Dismiss);
    s.preview_action(1, Action::Edit);
    assert_eq!(s.index, 0);
    assert_eq!(preview_ids(&s), [3, 2]);
    s.preview_action(2, Action::Edit);
    assert_eq!(s.index, 1);
    assert_eq!(s.current().label, "Sample");
    assert_eq!(preview_ids(&s), [3]);
    s.dismiss_all();
    assert!(preview_ids(&s).is_empty());
    assert_eq!(s.documents.len(), 3);
    s.switch(1);
    assert_eq!(s.current().label, "Test");
}

#[test]
fn eviction_and_import_never_retarget_a_stale_card() {
    let mut s = State::new();
    for _ in 0..HISTORY {
        s.simulate_capture(fixture());
    }
    s.insert(s.sample.clone());
    assert_eq!(s.documents.len(), HISTORY);
    assert_eq!(preview_ids(&s), [6, 5, 4, 3, 2]);
    s.preview_action(1, Action::Edit);
    assert_eq!(s.current().label, "Sample");
    s.preview_action(4, Action::Edit);
    assert_eq!(s.index, 3);
    assert_eq!(preview_ids(&s), [6, 5, 3, 2]);
}

#[test]
fn capture_and_editor_visibility_only_suspend_the_stack() {
    let mut app = App::new(AppSpec::new(
        "Test host",
        (880., 580.),
        State::new,
        ui::view,
    ));
    let mut s = State::new();
    s.preview = Some(desktop::overlay(&mut app));
    s.simulate_capture(fixture());
    s.simulate_capture(s.sample.clone());
    assert!(s.previews_visible);
    s.busy = Some(Job::Capture);
    s.update_visibility();
    assert!(!s.previews_visible);
    s.busy = None;
    s.update_visibility();
    assert!(s.previews_visible);
    s.focused = true;
    s.update_visibility();
    assert!(!s.previews_visible);
    s.focused = false;
    s.update_visibility();
    assert!(s.previews_visible);
    assert_eq!(preview_ids(&s), [2, 1]);
    s.dismiss_all();
    assert!(!s.previews_visible);
}

#[test]
fn failed_export_keeps_the_stack_and_opens_the_right_document() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.simulate_capture(fixture());
        s.simulate_capture(s.sample.clone());
        s.busy = Some(Job::Save);
        s.exported(Err("Folder unavailable".into()), Some(1), tx);
        assert_eq!(s.current().label, "Test");
        assert_eq!(s.status, "Folder unavailable");
        assert_eq!(preview_ids(s), [2, 1]);
    });
}

#[test]
fn rapid_exports_queue_by_id_and_skip_dismissed_previews() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.simulate_capture(fixture());
        s.simulate_capture(s.sample.clone());
        s.busy = Some(Job::Copy);
        s.preview_action(1, Action::Save);
        assert_eq!(s.queued_exports.front(), Some(&(1, Action::Save)));
        s.preview_action(1, Action::Dismiss);
        s.exported(Ok(()), Some(2), tx);
        assert!(s.queued_exports.is_empty());
        assert!(s.busy.is_none());
        assert!(s.confirmation.is_none());
        assert_eq!(preview_ids(s), [2]);
    });
}

#[test]
fn delay_indicator_follows_the_selected_option_without_moving_targets() {
    for reduced in [true, false] {
        let mut rt = runtime();
        rt.set_system_reduced_motion(reduced);
        let target = rt.find("delay-10").unwrap();
        click(&mut rt, "delay-3");
        click(&mut rt, "delay-10");
        if !reduced {
            for _ in 0..15 {
                rt.frame(0.02);
            }
        }
        assert_eq!(rt.state.delay, 10);
        assert_eq!(rt.find("delay-10").unwrap(), target);
        assert_eq!(rt.find("selected-delay").unwrap(), target);
    }
}

#[test]
fn export_feedback_stays_in_the_toolbar_and_clears_after_success() {
    let mut rt = runtime();
    click(&mut rt, "try");
    let canvas = rt.find("paper");
    for job in [Job::Copy, Job::Save, Job::Text] {
        rt.update(|s, tx| {
            s.busy = Some(job);
            s.exported(Ok(()), None, tx);
        });
        rt.frame(0.02);
        assert!(rt.find("CHECK").is_some());
        assert_eq!(rt.find("paper"), canvas);
        assert!(rt.state.status.is_empty());
        rt.update(|s, tx| {
            assert!(!s.poll(0., tx));
            s.confirmation = Some((job, Instant::now()));
            assert!(s.poll(0., tx));
        });
        rt.frame(0.2);
        assert!(rt.find("CHECK").is_none());
    }
    rt.update(|s, tx| {
        s.busy = Some(Job::Save);
        s.exported(Err("Save failed".into()), None, tx);
    });
    assert!(rt.state.confirmation.is_none());
    assert_eq!(rt.state.status, "Save failed");
}

#[test]
fn spotlights_share_one_shade_even_after_crop_and_overlap() {
    let mut doc = fixture();
    let source = doc.render().unwrap();
    doc.commit(mark(Tool::Spotlight, [30., 30.], [5., 5.]));
    doc.commit(mark(Tool::Spotlight, [19., 21.], [45., 41.]));
    doc.commit(mark(Tool::Crop, [10., 10.], [52., 52.]));
    let output = doc.render().unwrap();
    for (x, y, p) in output.enumerate_pixels() {
        let (x, y) = (x + 10, y + 10);
        let before = source[(x, y)];
        if (x < 30 && y < 30) || ((19..45).contains(&x) && (21..41).contains(&y)) {
            assert_eq!(p, &before);
        } else {
            assert_eq!(p[2], 108);
            assert_eq!(p[3], before[3]);
        }
    }
    doc.commit(mark(Tool::Crop, [46., 46.], [51., 51.]));
    assert_eq!(doc.render().unwrap()[(0, 0)], source[(46, 46)]);
}

#[test]
fn pixelation_is_bounded_and_does_not_uncover_solid_redaction() {
    let mut doc = fixture();
    let source = doc.render().unwrap();
    doc.commit(mark(Tool::Redact, [20., 15.], [24., 21.]));
    doc.commit(mark(Tool::Pixelate, [40., 34.], [16., 10.]));
    let output = image::load_from_memory(&doc.png().unwrap())
        .unwrap()
        .into_rgba8();
    assert_eq!(output[(16, 10)], output[(23, 14)]);
    assert_ne!(output[(16, 10)], output[(24, 10)]);
    assert_eq!(output[(21, 18)].0, [0, 0, 0, 255]);
    assert_eq!(output[(15, 20)], source[(15, 20)]);
    assert_eq!(output[(40, 16)], source[(40, 16)]);
    doc.undo();
    assert_eq!(doc.render().unwrap()[(16, 10)], source[(16, 10)]);
}

pub(crate) fn gesture<S: 'static>(rt: &mut Runtime<S>, (x, y): (f32, f32), (dx, dy): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.frame(0.02);
    rt.pointer_down(x, y);
    rt.frame(0.02);
    rt.pointer_move(x + dx / 2., y + dy / 2.);
    rt.frame(0.02);
    rt.pointer_move(x + dx, y + dy);
    rt.frame(0.02);
    rt.pointer_up(x + dx, y + dy);
    rt.frame(0.02);
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    rt.frame(0.02);
}

#[test]
fn selecting_near_an_alignment_guide_does_not_move_the_mark() {
    let mut rt = runtime();
    click(&mut rt, "try");
    rt.update(|s, _| {
        let f = s.current().frame();
        let x = f.w as f32 / 2.;
        let y = f.h as f32 / 2.;
        s.select_tool(Tool::Box);
        s.modify(|doc| {
            doc.commit(mark(Tool::Box, [x - 99., y - 240.], [x + 101., y - 140.]));
            doc.commit(mark(Tool::Box, [x - 100., y - 90.], [x + 100., y + 90.]));
        });
    });
    rt.frame(0.02);
    let before = rt.state.current().edits[1].bounds();
    click(&mut rt, "paper");
    assert_eq!(rt.state.selection.active, Some(1));
    assert_eq!(rt.state.current().edits[1].bounds(), before);
    assert_eq!(rt.state.current().undo_depth(), 2);
}

#[test]
fn edit_regions_in_place_with_one_undo_per_gesture() {
    let mut rt = runtime();
    click(&mut rt, "try");
    for tool in [
        Tool::Spotlight,
        Tool::Highlight,
        Tool::Pixelate,
        Tool::Redact,
        Tool::Box,
        Tool::Oval,
    ] {
        click(&mut rt, tool.name());
        let (x, y) = rt.find("paper").unwrap();
        gesture(&mut rt, (x + 100., y + 80.), (-100., -80.));
        let original = rt.state.current().edits[0].bounds();
        assert_eq!(rt.state.current().edits[0].tool, tool);
        press(&mut rt, Key::Escape);
        rt.pointer_move(x + 40., y + 40.);
        rt.frame(0.02);
        assert!(rt.find("selection").is_some());
        assert_eq!(rt.state.selection.cursor(), rune::Cursor::Grab);
        gesture(&mut rt, (x + 40., y + 40.), (32., -21.));
        let moved = rt.state.current().edits[0].bounds();
        assert!(moved.x > original.x && moved.y < original.y);
        assert_eq!((original.w, original.h), (moved.w, moved.h));
        assert_eq!(rt.state.current().edits.len(), 1);
        rt.pointer_move(x + 132., y + 59.);
        rt.frame(0.02);
        assert_eq!(rt.state.selection.cursor(), rune::Cursor::ResizeNwse);
        gesture(&mut rt, (x + 132., y + 59.), (23., 31.));
        let resized = rt.state.current().edits[0].bounds();
        assert_eq!((resized.x, resized.y), (moved.x, moved.y));
        assert!(resized.w > moved.w && resized.h > moved.h);
        press(&mut rt, Key::Left);
        assert_eq!(rt.state.current().edits[0].bounds().x, resized.x - 1);
        press(&mut rt, Key::Backspace);
        assert!(rt.state.current().edits.is_empty());
        click(&mut rt, "Undo");
        assert_eq!(rt.state.current().edits[0].bounds().x, resized.x - 1);
        click(&mut rt, "Undo");
        click(&mut rt, "Undo");
        assert_eq!(rt.state.current().edits[0].bounds(), moved);
        click(&mut rt, "Undo");
        assert_eq!(rt.state.current().edits[0].bounds(), original);
        click(&mut rt, "Redo");
        assert_eq!(rt.state.current().edits[0].bounds(), moved);
        click(&mut rt, "Undo");
        click(&mut rt, "Undo");
    }
}

#[test]
fn moving_an_older_region_tracks_crop_bounds_and_cancels_without_history() {
    let mut rt = runtime();
    rt.update(|s, _| {
        let mut doc = fixture();
        doc.commit(mark(Tool::Crop, [5., 5.], [75., 55.]));
        doc.commit(mark(Tool::Redact, [20., 20.], [40., 40.]));
        doc.commit(mark(Tool::Spotlight, [51., 14.], [71., 42.]));
        s.insert(doc);
        s.select_tool(Tool::Redact);
    });
    rt.frame(0.02);
    let (x, y) = rt.find("paper").unwrap();
    let old = rt.state.current().edits[1].bounds();
    let other = rt.state.current().edits[2].bounds();
    rt.pointer_move(x - 60., y);
    rt.pointer_down(x - 60., y);
    rt.pointer_move(x + 8., y + 36.);
    rt.frame(0.02);
    assert_ne!(rt.state.visible_marks().nth(1).unwrap().bounds(), old);
    assert_eq!(rt.state.current().edits[1].bounds(), old);
    rt.cancel_pointer();
    rt.frame(0.02);
    assert!(rt.state.pending.is_none());
    assert_eq!(rt.state.current().edits[1].bounds(), old);
    gesture(&mut rt, (x - 60., y), (-700., -700.));
    let moved = rt.state.current().edits[1].bounds();
    assert_eq!((moved.x, moved.y), (5, 5));
    assert_eq!(rt.state.current().edits[2].bounds(), other);
    assert_eq!(
        rt.state.current().render().unwrap()[(0, 0)].0,
        [0, 0, 0, 255]
    );
    click(&mut rt, "Undo");
    assert_eq!(rt.state.current().edits[1].bounds(), old);
    assert_eq!(rt.state.current().edits[2].bounds(), other);
}

#[test]
fn editor_tools_fit_at_each_toolbar_breakpoint() {
    let mut rt = runtime();
    rt.set_titlebar_inset(76.);
    rt.update(|s, _| s.insert(s.sample.clone()));
    rt.frame(0.);
    rt.frame(0.8);
    for width in [760., 821., 822., 860., 861., 880., 960., 961., 1024.] {
        rt.set_viewport((width, 480.), 2.);
        rt.frame(0.02);
        rt.frame(0.8);
        let mut right = 0.;
        let tools = Tool::ALL.into_iter().map(Tool::name);
        for id in ["new", "open"].into_iter().chain(tools).chain([
            "Coral",
            "White",
            "Thin",
            "Thick",
            "Undo",
            "Redo",
            "copy-text",
            "save",
            "copy",
        ]) {
            let item = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(id))
                .unwrap();
            let [x, _, w, _] = item.rect;
            assert!(
                x >= right && x + w <= width - 8.,
                "{id} at {width} {x} {w} {right}"
            );
            right = x + w;
        }
    }
}

#[test]
fn text_copy_writes_only_successful_results_from_live_cards() {
    let board = rune::clipboard::memory();
    board.set_text("previous");
    let mut rt = runtime();
    rt.use_clipboard(&board);
    rt.update(|s, tx| {
        s.simulate_capture(fixture());
        s.busy = Some(Job::Text);
        s.text_recognized(Err(ocr::EMPTY.into()), Some(1), tx);
        assert!(s.busy.is_none());
        assert_eq!(preview_ids(s), [1]);
        s.busy = Some(Job::Text);
        s.dismiss_all();
        s.text_recognized(Ok("stale".into()), Some(1), tx);
        assert!(s.busy.is_none());
    });
    rt.frame(0.02);
    assert_eq!(board.revision(), 1);
    rt.update(|s, tx| {
        s.busy = Some(Job::Text);
        s.text_recognized(Ok("Grüße\nRuneShot".into()), None, tx);
    });
    rt.frame(0.02);
    rt.frame(0.02);
    assert_eq!(board.text().unwrap().as_str(), "Grüße\nRuneShot");
    assert_eq!(rt.state.confirmation.unwrap().0, Job::Text);
}

#[test]
fn covered_pixels_cannot_influence_nearby_mosaic_colours() {
    let output = |secret: u8| {
        let mut doc = fixture();
        let mut pixels = image::RgbaImage::from_pixel(32, 32, image::Rgba([255; 4]));
        for y in 4..15 {
            for x in 3..12 {
                pixels[(x, y)] = image::Rgba([secret, 0, 0, 255]);
            }
        }
        doc.source.set(32, 32, pixels.into_raw());
        doc.commit(mark(Tool::Pixelate, [0., 0.], [31., 31.]));
        doc.commit(mark(Tool::Redact, [3., 4.], [12., 15.]));
        doc.render().unwrap()
    };
    assert_eq!(output(0), output(255));
}

#[test]
fn edited_cards_return_flattened_once_and_keep_editable_history() {
    let mut s = State::new();
    s.simulate_capture(fixture());
    s.simulate_capture(fixture());
    s.preview_action(1, Action::Edit);
    s.edit(Document::undo);
    assert!(s.pending_returns().is_empty());
    s.modify(|doc| doc.commit(mark(Tool::Redact, [10., 8.], [29., 25.])));
    s.modify(|doc| doc.commit(mark(Tool::Crop, [11., 9.], [28., 25.])));
    let (id, doc) = s.pending_returns().pop().unwrap();
    assert!(s.pending_returns().is_empty());
    let (image, png) = doc.preview_image().unwrap();
    assert_eq!(image.size(), (17, 16));
    let bytes = image::load_from_memory(&png).unwrap().into_rgba8();
    assert!(bytes.pixels().all(|p| p.0 == [0, 0, 0, 255]));
    image
        .with_rgba(|_, _, rgba| assert_eq!(rgba, bytes.as_raw()))
        .unwrap();
    s.finish_return(id, Ok((image, png)));
    assert_eq!(preview_ids(&s), [2, id]);
    s.preview_action(id, Action::Edit);
    s.edit(Document::undo);
    assert_eq!(s.current().frame().w, 80);
    let (old, doc) = s.pending_returns().pop().unwrap();
    s.edit(Document::redo);
    s.finish_return(old, doc.preview_image());
    assert_eq!(preview_ids(&s), [2]);
    let (new, doc) = s.pending_returns().pop().unwrap();
    s.dismiss_all();
    s.finish_return(new, doc.preview_image());
    assert!(preview_ids(&s).is_empty());
}

#[test]
fn rune_pinch_preserves_document_and_double_click_returns_to_fit() {
    let mut s = State::new();
    s.insert(s.sample.clone());
    let mut rt = Runtime::new(s, ui::view, (880., 580.), Env::default());
    rt.frame(0.);
    rt.magnify_event(rune::MagnifyEvent::new(1.).at(400., 280.));
    rt.frame(0.01);
    assert_eq!(rt.state.viewport.zoom, 2.);
    for _ in 0..2 {
        rt.pointer_move(400., 280.);
        rt.pointer_down(400., 280.);
        rt.frame(0.01);
        rt.pointer_up(400., 280.);
        rt.frame(0.01);
    }
    assert_eq!(rt.state.viewport.zoom, 1.);
    assert!(!rt.state.current().can_undo());
}

#[test]
fn restore_uses_dismissal_order_and_keeps_edits() {
    let mut s = State::new();
    s.simulate_capture(fixture());
    s.simulate_capture(fixture());
    s.retire_preview(0);
    s.retire_preview(1);
    s.documents[1]
        .doc
        .commit(mark(Tool::Redact, [1., 1.], [18., 18.]));
    s.restore_last();
    let jobs = s.pending_returns();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].1.render().unwrap()[(2, 2)].0, [0, 0, 0, 255]);
    s.restore_last();
    assert_eq!(s.pending_returns().len(), 1);
    s.restore_last();
    assert!(s.pending_returns().is_empty());
}
#[test]
fn numbering_survives_delete_undo_and_render() {
    let mut doc = fixture();
    for x in [1., 25., 50.] {
        let mut m = Mark::start(Tool::Number, 0xff0000, 20., [x, 1.]);
        m.number(1);
        doc.commit(m);
    }
    assert_eq!(doc.edits[2].label.as_ref().unwrap().text, "3");
    let before = doc.render().unwrap();
    assert_eq!(before[(5, 11)].0[3], 255);
    doc.remove(1);
    assert_eq!(doc.edits[1].label.as_ref().unwrap().text, "2");
    doc.undo();
    assert_eq!(before, doc.render().unwrap());
    doc.redo();
    assert_eq!(doc.edits[1].label.as_ref().unwrap().text, "2");
}
