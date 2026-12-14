# Building and testing RuneShot

Use macOS, the Xcode Command Line Tools and Rust 1.99.1 or later. Run the commands from the repository root. The first build fetches the locked crates and pinned Rune revision. No separate Rune checkout is needed.

## Local signing

For a quick trial, use the [ad hoc build](../README.md#build-on-macos). A reusable code-signing certificate helps macOS associate new builds with the same Screen Recording approval.

1. Run `security find-identity -p codesigning` to see your existing identities. Omit `-v` to include self-signed identities.
2. If you don't have an identity you'd like to reuse, open Keychain Access and choose **Certificate Assistant → Create a Certificate**. Name it `local-dev`, choose **Self Signed Root** and **Code Signing**, then create it once.
3. Save any edits and quit the running copy before updating. Build and open the signed bundle.

```sh
./scripts/bundle.sh
open target/RuneShot.app
```

The script uses `RUNESHOT_SIGN_IDENTITY`, then `DEV_CODESIGN_IDENTITY`, then `local-dev`. An identity can be a certificate name or SHA-1 fingerprint. The special value `-` requests ad hoc signing. The script stages and verifies the app and its OCR helper before replacing an existing bundle. To keep test builds separate, set `RUNESHOT_BUNDLE_DIR=target/adhoc`.

## If macOS keeps asking for screen access

An ad hoc signature identifies a [specific build](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements). Switching certificates can also require a new approval. The switch in Settings may still correspond to an earlier build. Launching through Cargo can associate the permission with your terminal.

1. Save your work and quit RuneShot.
2. In **System Settings → Privacy & Security → Screen & System Audio Recording**, select RuneShot and remove it with **−**. If the stale entry persists, `tccutil reset ScreenCapture local.runeshot.app` clears the Screen Recording decision for this bundle identifier. You will need to grant access again.
3. Run `open -R target/RuneShot.app` to locate the current build in Finder. Use **+** in Settings to add that copy and enable it.
4. Open RuneShot and try **Control + Shift + 4**.

## Checks

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The additional rendering and recognition tests require Metal, Apple Vision and FFmpeg. Generate the two sample fixtures first. They use the bundled artwork and simulated input.

```sh
cargo run --locked -- --snap target/home.png --scale 1
cargo run --locked -- --script scripts/annotate.json --snap target/markup.png --scale 1 --at 1.1
cargo test --locked -- --ignored --test-threads=1
```

To inspect the settings window or replay editing gestures, run these separately.

```sh
cargo run --locked -- --window settings --snap target/settings.png --scale 2
cargo run --locked -- --script scripts/regions.json --snap target/regions.png --scale 2 --at 2.2
```

Quit other copies before running a live build so the shortcuts are available. Use `cargo run --locked --release` for normal development. In a debug build, `cargo run --locked -- --preview-sample` opens a floating sample preview. `cargo run --locked -- --check-picker` simulates selection and dismissal without recording your screen.

## Code layout

- [main.rs](../src/main.rs) owns session history, shortcuts and background jobs. [ui.rs](../src/ui.rs) draws the capture window and editor.
- [area.rs](../src/area.rs) handles display coordinates and selection. [capture.rs](../src/capture.rs) wraps the macOS screenshot command.
- [desktop.rs](../src/desktop.rs), [quick_look.rs](../src/quick_look.rs) and [drag.rs](../src/drag.rs) manage the preview stack, enlarged previews and PNG drops.
- [document.rs](../src/document.rs), [selection.rs](../src/selection.rs) and [effects.rs](../src/effects.rs) implement reversible edits, handles and flattened exports.
- [ocr.rs](../src/ocr.rs) pipes the exported image to a [Swift helper](../src/recognize.swift) that runs Apple Vision. [macos](../macos) contains the Rust and Objective-C system integrations.

## README footage

The four silent loops in [assets/demo](../assets/demo) use original illustrations and a fictional ticket. HyperFrames choreographs the pointer and transitions. The region editor and adjustable picker use footage from the app with scripted input. The note and message field are sample destinations. Building or testing RuneShot does not require the animation tools.
