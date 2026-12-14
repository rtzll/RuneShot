//! Run Apple Vision in a small signed helper, away from Rune's event loop.
use std::io::Write;
use std::process::{Command, Stdio};

pub const EMPTY: &str = "No text found";
const FAILURE: &str = "Couldn’t read text from this image.";

pub fn recognize(png: &[u8]) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or(FAILURE)?;
    let mut command = if dir.ends_with("Contents/MacOS") {
        Command::new(dir.join("RuneShotOCR"))
    } else {
        // cargo run and integration tests have no .app bundle.
        let mut swift = Command::new("/usr/bin/xcrun");
        swift.args(["swift", "-e", include_str!("recognize.swift")]);
        swift
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn’t start text recognition — {e}"))?;
    let write = child.stdin.take().unwrap().write_all(png);
    let output = child.wait_with_output().map_err(|_| FAILURE)?;
    if write.is_err() || !output.status.success() {
        return Err(FAILURE.into());
    }
    let text = String::from_utf8(output.stdout).map_err(|_| FAILURE)?;
    if text.trim().is_empty() {
        return Err(EMPTY.into());
    }
    Ok(text)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::{
        capture,
        document::{Mark, Tool},
    };

    #[test]
    #[ignore = "requires macOS Vision and the home screenshot from docs/development.md"]
    fn vision_reads_the_export_and_ignores_blackout() {
        let mut doc = capture::load("target/home.png".as_ref(), "Test").unwrap();
        let text = recognize(&doc.png().unwrap()).unwrap().to_lowercase();
        assert!(text.contains("runeshot"));
        let (w, h) = doc.source.size();
        let mut cover = Mark::start(Tool::Redact, 0, 1., [0., 0.]);
        cover.extend([w as f32, h as f32]);
        doc.commit(cover);
        assert_eq!(recognize(&doc.png().unwrap()).unwrap_err(), EMPTY);
    }
}
