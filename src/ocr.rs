//! Run Apple Vision in a small signed helper, away from Rune's event loop.
use std::io::Write;
use std::process::{Command, Stdio};

pub const EMPTY: &str = "No text found";
const FAILURE: &str = "Couldn’t read text from this image.";

/// Use a longer fence than any literal run of backticks in the source.
pub fn markdown(text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{}\n{fence}", text.trim_end_matches('\n'))
}

pub fn recognize(png: &[u8]) -> Result<String, String> {
    scan(png).map(|r| r.text)
}

#[derive(serde::Deserialize)]
pub struct Reading {
    pub text: String,
    pub words: Vec<Word>,
}
#[derive(serde::Deserialize)]
pub struct Word {
    pub text: String,
    pub line: usize,
    pub rect: [f32; 4],
}

pub fn scan(png: &[u8]) -> Result<Reading, String> {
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
    let reading: Reading = serde_json::from_slice(&output.stdout).map_err(|_| FAILURE)?;
    if reading.text.trim().is_empty() {
        return Err(EMPTY.into());
    }
    Ok(reading)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::{
        capture,
        document::{Mark, Tool},
    };

    #[test]
    fn markdown_preserves_indentation_and_nested_fences() {
        assert_eq!(markdown("  hello\n```\n"), "````\n  hello\n```\n````")
    }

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
