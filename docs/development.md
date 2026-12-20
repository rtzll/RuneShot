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

Run `cargo run --locked -- --check-shortcuts` with other copies of RuneShot closed. The debug probe temporarily registers all eight configured bindings, attempts a conflicting change, checks the original registration and releases them. It leaves preferences unchanged.

## Generated tests with Tear

[Tear](https://github.com/anomalyco/tear) is a test-only dependency. The ordinary `cargo test --locked` run includes property tests and a short path through each model. The properties vary inputs such as display scales, crop bounds, overlapping masks, completion order and history age. They use generated images, an in-memory clipboard and temporary directories. The native checks above exercise Metal, Vision and the picker separately.

For longer sequences, run the models from the repository root. The first run builds the pinned CLI in `target/tear-tools`. No global installation is needed.

```sh
./scripts/tear.sh --seed 42 --runs 50
./scripts/tear.sh --test previews --seeds 101..104 --runs 150 --max-steps 50
./scripts/tear.sh --test editor --seed 42 --runs 1 --record target/tear-editor
```

- [Previews](../src/desktop/tear.rs) tracks capture IDs and selection order while the real stack receives hover, close, refresh, drag and cancellation events. A simulated destination supplies the outcome. Use a manual drop into another app to check macOS delivery.
- [Editor](../src/tear/editor.rs) exercises all eleven tools. It keeps whole versions so it can check undo, redo, layer order, marker numbering and restored pixels independently of the editor’s inverse operations.
- [Background work](../src/tear/lifecycle.rs) uses generated inputs to deliver results to the real handlers in different orders. The tests control when callbacks arrive. They do not control the OS thread scheduler or request Screen Recording access.

### Reproduce a failure

A failing model prints the shortened sequence and a `tpbt1_` token. Substitute the printed test ID and token below. Add `--record target/tear-replay` to save a recording and inspect it with `target/tear-tools/bin/tear view target/tear-replay`.

```sh
./scripts/tear.sh --test previews --replay '<tpbt1_token>' --twice
```

A failing property prints a `tpbt2_` token and saves a local example under `.tear-failures/`. Filter to that property when replaying. To try more inputs, set the seed and case count for a fresh run.

```sh
PBT_REPLAY='<tpbt2_token>' cargo test --locked --bin runeshot '<property_name>'
PBT_SEED=277 PBT_MAX_RUNS=500 cargo test --locked --bin runeshot tear::privacy
```

Keep a minimal regression test alongside the fix. Replay tokens depend on the test and its available choices.

## Code layout

- [main.rs](../src/main.rs) owns session state and dispatches jobs. [ui.rs](../src/ui.rs) builds Rune views. [settings.rs](../src/settings.rs), [shortcuts.rs](../src/shortcuts.rs) and [brushes.rs](../src/brushes.rs) manage preferences. Keep shortcut names and defaults in the command table.
- [area.rs](../src/area.rs) handles display-local selection, frozen frames and the loupe. [capture.rs](../src/capture.rs) wraps the system screenshot command. [scroll.rs](../src/scroll.rs) registers overlapping frames and rejects ambiguous matches. ScreenCaptureKit, native text rendering and login items live in [macos](../macos).
- [desktop.rs](../src/desktop.rs), [quick_look.rs](../src/quick_look.rs), [pin.rs](../src/pin.rs) and [drag.rs](../src/drag.rs) manage preview windows and file transfers. Use stable preview IDs across asynchronous callbacks because the stack can change mid-operation.
- [document.rs](../src/document.rs) stores source pixels and reversible edits. Its snapshot method copies the visible marks and shares the immutable source for background work. [history.rs](../src/history.rs) serializes and expires optional disk copies.
- [selection.rs](../src/selection.rs), [label.rs](../src/label.rs) and [effects.rs](../src/effects.rs) work in source pixels. [viewport.rs](../src/viewport.rs) maps those pixels into the editor. [compare.rs](../src/compare.rs) provides a temporary overlay. [combine.rs](../src/combine.rs) and [backdrop.rs](../src/backdrop.rs) create new documents.
- [ocr.rs](../src/ocr.rs) pipes flattened images to a [Swift helper](../src/recognize.swift). Vision returns JSON with text and normalized word boxes. [live_text.rs](../src/live_text.rs) orders the words for selection. [sensitive.rs](../src/sensitive.rs) suggests masks and commits accepted groups as one undoable edit.

## Demo footage

The [README](../README.md) and [gallery](demos.md) use the GIF and MP4 pairs in [assets/demo](../assets/demo). Use a Markdown image linked to the MP4 so local previews can play the GIF. The ten gallery clips are silent six-second loops at 640 × 360 for GIF and 1920 × 1080 for video.

The artwork and ferry tickets are fictional. The editor, picker and preview sequences use Rune views with scripted input. HyperFrames choreographs the pointer and transitions. The desktop, pin movement, scrolling content and destination fields are staged. Building and testing RuneShot does not require HyperFrames.
