# RuneShot

Take a few screenshots in a row without leaving your app. RuneShot keeps them in a stack on your Mac. Drag one into a document, copy the text inside it, or mark it up before sharing. Built in Rust with [Rune](https://github.com/anomalyco/rune).

[![Three selections of a coastal illustration stack in the bottom-left corner. The lighthouse is dragged from the stack into a note.](assets/demo/hero.gif)](assets/demo/hero.mp4)

[Watch in 1080p](assets/demo/hero.mp4) · [Build on macOS](#build-on-macos) · [Demos](#demos) · [Shortcuts](#capture-shortcuts) · [User guide](docs/guide.md)

## Build on macOS

You'll need Rust 1.99.1 or later and the Xcode Command Line Tools. From the repository root, build and open the menu bar app.

```sh
RUNESHOT_SIGN_IDENTITY=- ./scripts/bundle.sh
open target/RuneShot.app
```

Press **Control + Shift + 4**, release the keys, then drag across the screen. If macOS asks for access, enable RuneShot in **System Settings → Privacy & Security → Screen & System Audio Recording** and relaunch the app.

The command above uses an ad hoc signature. If you rebuild often, [set up a reusable signing identity](docs/development.md#local-signing) so macOS can recognize updates. No paid developer account is required.

## Demos

[Capture](#capture) · [Previews](#work-from-the-preview) · [Text and privacy](#text-and-privacy) · [Editing](#edit-and-compare)

Click any GIF to watch the 1080p video. The [six-second gallery](docs/demos.md) collects the ten newest demos.

### Capture

**Choose the edges.** Press **⌃⇧8** to freeze the screen. The magnifier follows the pointer so you can start your selection on the right pixel.

[![A magnifier follows the crosshair as a mountain view is selected, resized and moved.](assets/demo/loupe.gif)](assets/demo/loupe.mp4)

**Adjust before capturing.** Drag inside the selection to move it, pull a corner to resize it or use the arrow keys to nudge it. Press **Return** to capture. **⌃⇧7** captures the same area again.

[![An off-center selection moves across a mountain sunset, expands to include the reflection and becomes a preview.](assets/demo/adjust.gif)](assets/demo/adjust.mp4)

**Capture a long page.** Press **⌃⇧0** and select the scrolling content. Scroll down slowly, keeping part of the previous view visible. Click **Done** to get one tall image.

[![Three ferry tickets scroll past as the height counter grows. The finished image shows all three tickets.](assets/demo/scroll.gif)](assets/demo/scroll.mp4)

### Work from the preview

New captures stack at the bottom left. Hover to **Copy**, **Save** or **Copy Text**. Hold **Space** for a closer look. Drag a preview into another app to drop a full-resolution PNG, or click it to open the editor. **⌃⇧9** brings back the last dismissed preview.

**Pin a reference.** Hover over a preview and press **P** to keep it above other windows. Drag to move it, pull the lower-right handle to resize it or hold **Option** while scrolling to adjust opacity.

[![A pinned ticket moves across a sunset, grows from its lower corner and fades to reveal the view behind it.](assets/demo/pin.gif)](assets/demo/pin.mp4)

**Combine screenshots.** **⌘-click** previews in order. Drag the group to drop separate PNGs, or choose a layout and click **Combine** for a single image. Shift-click the layout control to change spacing and Option-click to change the background.

[![Two tickets are selected in the stack and combined into one image below the originals.](assets/demo/stack.gif)](assets/demo/stack.mp4)

Previews stay until you act on them or they leave the six-image history. To change the corner, enable auto-dismiss or choose a save folder, right-click the menu bar icon and open **Settings**.

### Text and privacy

**Copy text from the screen.** Press **⌃⇧6** and draw around the text. Apple Vision reads the selection on your Mac. Paste it with **⌘V**.

[![A booking code is selected on a ferry ticket, recognized as COVE-4827 and pasted into a message draft.](assets/demo/text.gif)](assets/demo/text.mp4)

**Select words and review redactions.** Open a preview, press **L** and drag across words. Press **⌘C** to copy or **⇧⌘M** to copy as Markdown. Orange highlights flag possible sensitive details. Review them before applying the covers and check for anything recognition missed.

[![Words on a sample ticket are selected in blue. After review, a suggested email address is covered in black.](assets/demo/words.gif)](assets/demo/words.mp4)

**Cover sensitive details.** Use **Redact** for a solid black cover. **Pixelate** creates a mosaic that may leave details recognizable. **Spotlight** dims everything outside the selection.

[![RuneShot covers the booking code, pixelates a sample barcode and moves a spotlight to frame the departure time and pier.](assets/demo/markup.gif)](assets/demo/markup.mp4)

### Edit and compare

**Number steps and adjust arrows.** Press **N** and click to number details in order. Press **A** to draw an arrow. Drag its shaft to move it or either endpoint to change where it points.

[![Three numbered markers identify the departure, pier and seat. A marker moves and an arrow points to the time.](assets/demo/steps.gif)](assets/demo/steps.mp4)

**Add a label.** Press **T**, click and type. Toggle the background with **Aa**, then press **Return**. Drag the label to move it or double-click to edit.

[![A Golden hour label moves beside the sun, with an arrow pointing at the horizon.](assets/demo/labels.gif)](assets/demo/labels.mp4)

**Inspect a detail.** Pinch to zoom around the pointer and scroll to pan. Double-click to switch between actual pixels and the fitted view.

[![The editor zooms in on the sun and birds, pans over the lake and returns to the full landscape.](assets/demo/zoom.gif)](assets/demo/zoom.mp4)

**Compare two captures.** Repeat an area with **⌃⇧7**, open the newer preview and press **V**. Drag the divider to see what changed. Press **Escape** when you’re done.

[![Drag a divider to compare a ticket to Beacon Island with a revised ticket to Port Marina.](assets/demo/compare.gif)](assets/demo/compare.mp4)

**Frame a copy.** Press **D** to try five backgrounds. Adjust padding, corners and shadow, then click **Create copy** to keep the original editable.

[![A ferry ticket is shown against different gradients with changing padding, corners and shadow.](assets/demo/style.gif)](assets/demo/style.mp4)

## Capture shortcuts

Hold **Control** (⌃) and **Shift** (⇧) together with the number key. Change these defaults in **Settings → Keyboard shortcuts**.

| Shortcut | Action |
| --- | --- |
| **⌃⇧4** | Select an area and capture on release |
| **⌃⇧8** | Adjust an area before capturing |
| **⌃⇧7** | Repeat the last area on its original display |
| **⌃⇧6** | Select an area and copy its text |
| **⌃⇧5** | Capture a window without its shadow |
| **⌃⇧3** | Capture the main display |
| **⌃⇧0** | Select an area to scroll, then press again to finish |
| **⌃⇧9** | Restore the last dismissed preview |

On macOS 14 and later, area selection freezes the screen and shows a magnifier. Scrolling capture requires macOS 14 or later.

## Where your screenshots go

By default RuneShot keeps the last six images in memory until you quit. **Settings → Local history** can keep flattened PNGs on this Mac for 1, 7 or 30 days. **Save** writes a PNG to `~/Pictures/RuneShot` by default. RuneShot uses temporary files for capture and drag-and-drop and does not upload your screenshots.

The [user guide](docs/guide.md) covers temporary files, editor shortcuts and settings. The [development guide](docs/development.md) covers signing, permissions, tests and the code layout. Run `cargo test --locked` for the regular suite and `./scripts/tear.sh` for [generated interaction sequences](docs/development.md#generated-tests-with-tear).

## License

[MIT](LICENSE)
