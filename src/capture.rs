use std::path::Path;
use std::process::Command;

use crate::document::Document;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Area,
    Precision,
    Region(crate::area::Area),
    Text,
    Window,
    Screen,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Area | Self::Precision | Self::Region(_) => "Area",
            Self::Text => "Text",
            Self::Window => "Window",
            Self::Screen => "Screen",
        }
    }
    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Area => "⌃⇧4",
            Self::Precision => "⌃⇧8",
            Self::Region(_) => "⌃⇧7",
            Self::Text => "⌃⇧6",
            Self::Window => "⌃⇧5",
            Self::Screen => "⌃⇧3",
        }
    }
    fn flags(self) -> &'static [&'static str] {
        match self {
            Self::Area | Self::Precision | Self::Text => &["-i", "-s"],
            Self::Region(_) => &[],
            Self::Window => &["-i", "-w", "-o"],
            Self::Screen => &["-m"],
        }
    }
}

pub fn load(path: &Path, label: &'static str) -> Result<Document, String> {
    Document::decode(&read_image(path)?, label)
}

fn read_image(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = path.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > 256 * 1024 * 1024 {
        return Err("Choose an image file under 256 MB.".into());
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

pub struct Shot {
    pub doc: Document,
    pub png: Vec<u8>,
}

pub fn capture(mode: Mode) -> Result<Option<Shot>, String> {
    run(Command::new("/usr/sbin/screencapture"), mode)
}

fn run(mut command: Command, mode: Mode) -> Result<Option<Shot>, String> {
    let dir = tempfile::Builder::new()
        .prefix("runeshot-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let path = dir.path().join("capture.png");
    command.args(["-x", "-t", "png"]).args(mode.flags());
    if let Mode::Region(area) = mode {
        command.arg(area.flag());
    }
    let result = command.arg(&path).output().map_err(|e| e.to_string())?;
    if result.status.success() && path.is_file() {
        // Keep the original PNG for dragging, without keeping the capture file on disk.
        let png = read_image(&path)?;
        let doc = Document::decode(&png, mode.name())?;
        return Ok(Some(Shot { doc, png }));
    }
    // Escape exits the interactive picker without producing a file.
    if matches!(
        mode,
        Mode::Area | Mode::Precision | Mode::Text | Mode::Window
    ) && !path.exists()
        && result.stderr.is_empty()
    {
        return Ok(None);
    }
    Err(
        "Capture failed. Check Screen Recording access in System Settings → Privacy & Security."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_picker_is_not_a_permission_failure() {
        assert!(
            run(Command::new("/usr/bin/false"), Mode::Area)
                .unwrap()
                .is_none()
        );
        assert!(run(Command::new("/usr/bin/false"), Mode::Screen).is_err());
        let mut denied = Command::new("/bin/sh");
        denied.args(["-c", "echo 'not permitted' >&2; exit 1"]);
        assert!(run(denied, Mode::Window).is_err());
    }

    #[test]
    fn captures_use_unique_private_files_and_clean_up() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("path.txt");
        for (mode, flags) in [
            (Mode::Area, "-i -s"),
            (Mode::Text, "-i -s"),
            (Mode::Window, "-i -w -o"),
            (Mode::Screen, "-m"),
        ] {
            let mut cmd = Command::new("/bin/sh");
            cmd.env("LOG", &log).env("FLAGS", flags).args([
                "-c",
                r#"
                for last; do :; done
                test "$*" = "-x -t png $FLAGS $last" || { echo bad-flags >&2; exit 2; }
                printf %s "$last" > "$LOG"
                cp assets/AppIcon.png "$last"
            "#,
                "test-capture",
            ]);
            let Shot { doc, png } = run(cmd, mode).unwrap().unwrap();
            assert_eq!(png, crate::tests::PNG);
            assert_eq!(doc.source.size(), (1024, 1024));
            assert_eq!(doc.label, mode.name());
            assert!(
                !Path::new(&std::fs::read_to_string(&log).unwrap())
                    .parent()
                    .unwrap()
                    .exists()
            );
        }
    }
}
