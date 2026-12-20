//! Opt-in local history. A single worker serializes atomic writes with
//! expiration. Never archive clipboard imports, samples, or undo data.
use crate::{CardState, Document, Entry, HISTORY, State};
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
fn directory() -> Option<PathBuf> {
    std::env::home_dir().map(|h| h.join("Library/Application Support/RuneShot/History"))
}
const DAY: u128 = 86_400_000_000_000;
fn prune(dir: &Path, days: u8, at: u128) -> io::Result<Vec<(u128, PathBuf)>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    if dir.symlink_metadata()?.file_type().is_symlink() {
        return Err(io::Error::other("History folder is a symbolic link."));
    }
    let mut list = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        if !file.file_type()?.is_file() {
            continue;
        }
        let name = file.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_prefix("shot-"))
            .and_then(|s| s.strip_suffix(".png"))
            .and_then(|s| s.parse::<u128>().ok())
        else {
            continue;
        };
        list.push((id, file.path()));
    }
    list.sort_unstable_by_key(|(id, _)| std::cmp::Reverse(*id));
    let keep = list
        .iter()
        .take(HISTORY)
        .take_while(|(id, _)| days > 0 && at.saturating_sub(*id) < days as u128 * DAY)
        .count();
    for (_, path) in list.drain(keep..) {
        fs::remove_file(path)?;
    }
    Ok(list)
}
// Keep at most one queued version per capture, even during a long key repeat.
// Never hold the lock while rendering, encoding or writing to disk.
type Pending = Arc<Mutex<BTreeMap<u128, Document>>>;
pub struct Archive {
    pending: Pending,
    sender: Option<mpsc::SyncSender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Archive {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}
impl Archive {
    pub fn add(&self, doc: &Document) -> u128 {
        let id = now();
        self.update(id, doc);
        id
    }
    pub fn update(&self, key: u128, doc: &Document) {
        if let Some(tx) = &self.sender {
            let snapshot = doc.snapshot();
            let mut queue = self.pending.lock().expect("history queue");
            queue.insert(key, snapshot);
            if queue.len() > HISTORY {
                queue.pop_first();
            }
            drop(queue);
            // A full channel already has a wakeup for this batch.
            let _ = tx.try_send(());
        }
    }
}
fn run(
    dir: &Path,
    days: u8,
    pending: Pending,
    rx: mpsc::Receiver<()>,
    restore: bool,
    app: rune::AppHandle<State>,
) -> Result<(), String> {
    let fail = |e: io::Error| e.to_string();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(fail)?;
    let files = prune(dir, days, now()).map_err(fail)?;
    if restore {
        let docs: Vec<_> = files
            .into_iter()
            .filter_map(|(id, path)| {
                crate::capture::load(&path, "History")
                    .ok()
                    .map(|doc| Entry {
                        area: None,
                        archive: Some(id),
                        doc,
                        preview: CardState::Hidden,
                    })
            })
            .collect();
        app.update(move |s, _| {
            if s.preferences.days == days && s.archive.is_some() {
                s.documents.extend(docs);
                s.documents.truncate(HISTORY);
            }
        });
    }
    loop {
        match rx.recv_timeout(Duration::from_secs(900)) {
            Ok(()) => {
                let batch = std::mem::take(&mut *pending.lock().expect("history queue"));
                for (key, doc) in batch {
                    let path = dir.join(format!("shot-{key}.png"));
                    if let Err(e) = doc.save(&path) {
                        if path.exists() {
                            fs::remove_file(path).map_err(fail)?;
                        }
                        return Err(e);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        prune(dir, days, now()).map_err(fail)?;
    }
}
impl State {
    pub fn configure_history(&mut self, days: u8) {
        let Some(dir) = directory() else { return };
        let Some(app) = self.app.clone() else { return };
        // Disconnect and flush the old worker before pruning or restoring.
        self.archive.take();
        if days == 0 {
            for e in &mut self.documents {
                e.archive = None
            }
            if let Err(e) = prune(&dir, 0, now()) {
                self.status = format!("Couldn’t clear local history: {e}");
                app.open()
            }
            return;
        }
        let restore = self.preferences.days == 0 && self.documents.is_empty();
        let (sender, rx) = mpsc::sync_channel(1);
        let pending = Pending::default();
        let queue = pending.clone();
        let worker = std::thread::spawn(move || {
            if let Err(e) = run(&dir, days, queue, rx, restore, app.clone()) {
                app.update(move |s, _| {
                    s.status = format!("Local history stopped: {e}");
                    if let Some(app) = &s.app {
                        app.open()
                    }
                });
            }
        });
        self.archive = Some(Archive {
            pending,
            sender: Some(sender),
            worker: Some(worker),
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tear_pbt::test(runs = 32)]
    fn pruning_preserves_newest_live_captures_only(ages: [u8; 12], window: u8) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let days = [0, 1, 7, 30][usize::from(window % 4)];
        let at = 100 * DAY;
        let mut valid = vec![];
        for (i, age) in ages.into_iter().enumerate() {
            let elapsed = u128::from(age % 36) * DAY + i as u128;
            let id = at - elapsed;
            fs::write(root.join(format!("shot-{id}.png")), []).unwrap();
            if elapsed < days as u128 * DAY {
                valid.push(id);
            }
        }
        let other = root.join("other.png");
        fs::write(&other, b"keep").unwrap();
        valid.sort_unstable();
        let expected: Vec<_> = valid.into_iter().rev().take(HISTORY).collect();
        for _ in 0..2 {
            let kept = prune(root, days, at).unwrap();
            assert_eq!(kept.iter().map(|(id, _)| *id).collect::<Vec<_>>(), expected);
            assert_eq!(fs::read_dir(root).unwrap().count(), expected.len() + 1);
            assert_eq!(fs::read(&other).unwrap(), b"keep");
        }
    }

    #[test]
    fn flush_writes_only_the_latest_flattened_edit_for_each_capture() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("History");
        let (sender, rx) = mpsc::sync_channel(1);
        let pending = Pending::default();
        let archive = Archive {
            pending: pending.clone(),
            sender: Some(sender),
            worker: None,
        };
        let mut doc = Document::from_image(
            image::RgbaImage::from_pixel(32, 24, image::Rgba([255; 4])),
            "Test",
        );
        let first = archive.add(&doc);
        let second = first + 1;
        archive.update(second, &doc);
        let mut mask = crate::Mark::start(crate::Tool::Redact, 0, 1., [2., 2.]);
        mask.extend([30., 22.]);
        doc.commit(mask);
        for _ in 0..64 {
            archive.update(first, &doc);
        }
        assert_eq!(pending.lock().unwrap().len(), 2);
        drop(archive);
        let app = rune::App::new(rune::AppSpec::new(
            "Test",
            (880., 580.),
            State::new,
            crate::ui::view,
        ));
        run(&dir, 1, pending, rx, false, app.handle()).unwrap();
        let saved = prune(&dir, 1, now()).unwrap();
        assert_eq!(saved.len(), 2);
        let pixel = |i: usize| {
            let restored = crate::capture::load(&saved[i].1, "History").unwrap();
            assert!(!restored.can_undo());
            restored.render().unwrap()[(12, 12)].0
        };
        assert_eq!(pixel(0), [255; 4]);
        assert_eq!(pixel(1), [0, 0, 0, 255]);
    }
    #[test]
    fn expires_only_owned_files_respects_capacity_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        for n in 1..=12 {
            fs::write(path.join(format!("shot-{}.png", n * DAY)), []).unwrap();
        }
        fs::write(path.join("mine.png"), []).unwrap();
        assert_eq!(prune(path, 30, 12 * DAY).unwrap().len(), HISTORY);
        assert_eq!(prune(path, 1, 12 * DAY).unwrap().len(), 1);
        assert!(prune(path, 0, 12 * DAY).unwrap().is_empty());
        assert!(path.join("mine.png").exists());
    }
}
