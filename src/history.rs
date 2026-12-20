//! Opt-in local history. A single worker serializes atomic writes with
//! expiration. Never archive clipboard imports, samples, or undo data.
use crate::{CardState, Document, Entry, HISTORY, State};
use std::{
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::mpsc,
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
enum Work {
    Write(u128, Document),
    Clear,
}
pub struct Archive {
    sender: Option<mpsc::Sender<Work>>,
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
            let _ = tx.send(Work::Write(key, doc.clone()));
        }
    }
}
fn run(
    dir: &Path,
    days: u8,
    rx: mpsc::Receiver<Work>,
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
            Ok(Work::Write(key, doc)) => {
                let path = dir.join(format!("shot-{key}.png"));
                if let Err(e) = doc.save(&path) {
                    if path.exists() {
                        fs::remove_file(path).map_err(fail)?;
                    }
                    return Err(e);
                }
            }
            Ok(Work::Clear) => {
                prune(dir, 0, now()).map_err(fail)?;
                return Ok(());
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
        if let Some(old) = self.archive.take() {
            if days == 0
                && let Some(tx) = &old.sender
            {
                let _ = tx.send(Work::Clear);
            }
            drop(old);
        }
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
        let (sender, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            if let Err(e) = run(&dir, days, rx, restore, app.clone()) {
                app.update(move |s, _| {
                    s.status = format!("Local history stopped: {e}");
                    if let Some(app) = &s.app {
                        app.open()
                    }
                });
            }
        });
        self.archive = Some(Archive {
            sender: Some(sender),
            worker: Some(worker),
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
