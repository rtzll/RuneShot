//! Drive completions explicitly. The native window state stays on the test
//! thread, and the clipboard and all image data belong to this trial.
use crate::{Action, CardState, Document, HISTORY, Job, Mark, State, Tool};
use image::{Rgba, RgbaImage};
use rune::{Env, Runtime, el};
use tear_pbt::Arbitrary;

fn picture(id: u8) -> Document {
    Document::from_image(
        RgbaImage::from_pixel(12, 8, Rgba([id, 99, 51, 255])),
        "Test",
    )
}

#[derive(Clone, Debug, Arbitrary)]
enum Event {
    Capture,
    Import,
    Dismiss(u8),
    DismissAll,
    Restore,
    Redact(u8),
    Undo(u8),
    Finish(u8),
    Fail(u8),
}

fn visible(s: &State) -> Vec<u64> {
    s.documents.iter().filter_map(|e| e.preview.id()).collect()
}

fn finish(s: &mut State, (id, doc): (u64, Document), fail: bool) {
    let before = visible(s);
    let status = s.status.clone();
    let pending = s
        .documents
        .iter()
        .position(|e| matches!(e.preview, CardState::Rendering(token) if token == id));
    let result = if fail {
        Err("Encoding failed".into())
    } else {
        doc.preview_image()
    };
    s.finish_return(id, result);
    match pending {
        None => {
            assert_eq!(visible(s), before);
            assert_eq!(s.status, status);
        }
        Some(i) if fail => assert!(matches!(s.documents[i].preview, CardState::Changed)),
        Some(i) => assert_eq!(s.preview_index(id), Some(i)),
    }
}

#[tear_pbt::test(runs = 64)]
fn delayed_renders_only_update_their_original_document(events: Vec<Event>) {
    use Event::*;
    let mut s = State::with_sample(picture(0));
    let mut pending = Vec::new();
    s.simulate_capture(picture(1));
    for (n, event) in [Redact(0), Restore].into_iter().chain(events).enumerate() {
        let index = |i: u8| usize::from(i) % s.documents.len();
        match event {
            Capture => s.simulate_capture(picture(n as u8 + 2)),
            Import => s.insert(picture(n as u8 + 2)),
            Dismiss(i) => s.retire_preview(index(i)),
            DismissAll => s.dismiss_all(),
            Restore => s.restore_last(),
            Redact(i) | Undo(i) => {
                s.index = index(i);
                if matches!(event, Undo(_)) {
                    s.edit(Document::undo)
                } else {
                    let mut m = Mark::start(Tool::Redact, 0, 1., [0., 0.]);
                    m.extend([1. + (n % 10) as f32, 6.]);
                    s.modify(|doc| doc.commit(m));
                }
            }
            Finish(i) | Fail(i) if !pending.is_empty() => {
                let job = pending.remove(usize::from(i) % pending.len());
                finish(&mut s, job, matches!(event, Fail(_)));
            }
            _ => {}
        }
        pending.extend(s.pending_returns());
        assert!(s.documents.len() <= HISTORY && s.index < s.documents.len());
        for (i, e) in s.documents.iter().enumerate() {
            if let CardState::Ready(id, pixels) = &e.preview {
                assert_eq!(s.preview_index(*id), Some(i));
                let expected = e.doc.render().unwrap();
                pixels
                    .with_rgba(|_, _, rgba| assert_eq!(rgba, expected.as_raw()))
                    .unwrap();
            }
        }
    }
    for job in pending.into_iter().rev() {
        finish(&mut s, job, false);
    }
    assert!(
        !s.documents
            .iter()
            .any(|e| matches!(e.preview, CardState::Rendering(_)))
    );
}

#[tear_pbt::test(runs = 40)]
fn ocr_completion_never_overwrites_the_clipboard_for_a_retired_card(
    newer: u8,
    dismiss: bool,
    empty: bool,
) {
    let mut s = State::with_sample(picture(0));
    s.simulate_capture(picture(1));
    s.busy = Some(Job::Text);
    let n = usize::from(newer) % (HISTORY + 2);
    for i in 0..n {
        s.simulate_capture(picture(i as u8 + 2));
    }
    if dismiss {
        s.preview_action(1, Action::Dismiss);
    }
    let board = rune::clipboard::memory();
    board.set_text("previous");
    let mut rt = Runtime::new(s, |_, _| el(), (16., 16.), Env::default());
    rt.use_clipboard(&board);
    let answer = if empty {
        Err(crate::ocr::EMPTY.into())
    } else {
        Ok("Ticket".into())
    };
    rt.update(|s, tx| s.text_recognized(answer, Some(1), tx));
    rt.frame(0.);
    rt.frame(0.02);
    let live = !dismiss && n < HISTORY && !empty;
    assert_eq!(
        board.text().unwrap().as_str(),
        if live { "Ticket" } else { "previous" }
    );
    assert!(rt.state.busy.is_none());
}

#[tear_pbt::test(runs = 64)]
fn queued_exports_keep_click_order_across_eviction(requests: Vec<(u8, u8)>, evict: u8, fail: bool) {
    let mut s = State::with_sample(picture(0));
    for id in 1..=HISTORY {
        s.simulate_capture(picture(id as u8));
    }
    s.busy = Some(Job::Copy);
    let mut expected = Vec::new();
    for (target, kind) in requests {
        let id = 1 + u64::from(target) % HISTORY as u64;
        let action = [Action::Text, Action::Save, Action::Copy][usize::from(kind % 3)];
        s.preview_action(id, action);
        expected.push((id, action));
    }
    let count = usize::from(evict) % (HISTORY + 1);
    for _ in 0..count {
        s.insert(picture(0));
    }
    assert!(s.queued_exports.iter().copied().eq(expected));
    // With no desktop attached, a completion drains stale requests without
    // starting clipboard, filesystem or Vision jobs for the remaining IDs.
    let origin = HISTORY as u64;
    let before = visible(&s);
    let result = if fail {
        Err("Copy failed".into())
    } else {
        Ok(())
    };
    s.exported(result, Some(origin), &mut rune::Tx::default());
    assert_eq!(visible(&s), before);
    assert!(s.busy.is_none() && s.queued_exports.is_empty());
    assert_eq!(s.index, if fail && count < HISTORY { count } else { 0 });
}

#[tear_pbt::test(runs = 12)]
fn simultaneous_saves_preserve_existing_files_and_every_new_capture(count: u8) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let name = "Evening 🌅.png";
    let original = folder.join(name);
    std::fs::write(&original, b"existing").unwrap();
    let writers = 2 + count % 5;
    let start = std::sync::Barrier::new(writers.into());
    std::thread::scope(|scope| {
        for id in 1..=writers {
            let ready = &start;
            scope.spawn(move || {
                let doc = picture(id);
                ready.wait();
                let path = doc.save_unique(folder, name).unwrap();
                assert_eq!(image::open(path).unwrap().to_rgba8(), doc.render().unwrap());
            });
        }
    });
    assert_eq!(std::fs::read(original).unwrap(), b"existing");
    assert_eq!(
        std::fs::read_dir(folder).unwrap().count(),
        usize::from(writers) + 1
    );
}
