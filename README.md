# RuneShot

Take a few screenshots in a row without leaving your app. RuneShot keeps them in a stack on your Mac. Drag one into a document, copy the text inside it, or mark it up before sharing. Built in Rust with [Rune](https://github.com/anomalyco/rune).

[![Three selections of a coastal illustration stack in the bottom-left corner. The lighthouse is dragged from the stack into a note.](assets/demo/hero.gif)](assets/demo/hero.mp4)

[Watch in 1080p](assets/demo/hero.mp4) · [Build on macOS](#build-on-macos) · [Shortcuts](#capture-shortcuts) · [Demo gallery](docs/demos.md) · [User guide](docs/guide.md)

## Build on macOS

You'll need Rust 1.99.1 or later and the Xcode Command Line Tools. From the repository root, build and open the menu bar app.

```sh
RUNESHOT_SIGN_IDENTITY=- ./scripts/bundle.sh
open target/RuneShot.app
```

Press **Control + Shift + 4**, release the keys, then drag across the screen. If macOS asks for access, enable RuneShot in **System Settings → Privacy & Security → Screen & System Audio Recording** and relaunch the app.

The command above uses an ad hoc signature. If you rebuild often, [set up a reusable signing identity](docs/development.md#local-signing) so macOS can recognize updates. No paid developer account is required.

## Work from the preview

New captures stack at the bottom left. Hover to **Copy**, **Save** or **Copy Text**. Hold **Space** for a closer look. Drag a preview into another app to drop a full-resolution PNG, or click it to open the editor.

Hover and press **P** to pin a reference above your other windows. **⌘-click** several previews in order, then drag the group as separate PNGs or choose **Combine** for a single image. **⌃⇧9** brings back the last dismissed preview.

Previews stay until you act on them or they leave the six-image history. To change the corner, enable auto-dismiss or choose a save folder, right-click the menu bar icon and open **Settings**.

### Copy text from an image

Press **Control + Shift + 6** and draw around the text. Paste it with **⌘V**. Apple Vision reads the selection on your Mac.

[![A booking code is selected on a ferry ticket, recognized as COVE-4827 and pasted into a message draft.](assets/demo/text.gif)](assets/demo/text.mp4)

[Watch in 1080p](assets/demo/text.mp4)

Open a preview and press **L** to select individual words, review suggested redactions or copy a selection as Markdown with **⇧⌘M**. Always check for missed details before sharing.

### Mark up a screenshot

Press **N** for numbered steps or **T** for a text label. Drag an arrow by its shaft or either endpoint. Drag a region to move it, or pull a corner to resize it. **Spotlight** dims everything outside the selection. **Pixelate** creates a mosaic that may leave details recognizable. Use **Redact** for a solid black cover over sensitive text.

[![RuneShot covers the booking code, pixelates a sample barcode and moves a spotlight to frame the departure time and pier.](assets/demo/markup.gif)](assets/demo/markup.mp4)

[Watch in 1080p](assets/demo/markup.mp4)

### Get the edges right

Press **Control + Shift + 8** to adjust an area before capturing it. Move the selection, resize a corner, or nudge it with the arrow keys. Press **Return** to capture. **Control + Shift + 7** captures that same area again.

[![An off-center selection moves across a mountain sunset, expands to include the reflection and becomes a preview.](assets/demo/adjust.gif)](assets/demo/adjust.mp4)

[Watch in 1080p](assets/demo/adjust.mp4)

### Compare two captures

After repeating an area, open the newer preview and press **V**. Drag the divider to compare it with the previous capture. Press **Escape** when you’re done.

[![Drag a divider to compare a ticket to Beacon Island with a revised ticket to Port Marina.](assets/demo/compare.gif)](assets/demo/compare.mp4)

[Watch in 1080p](assets/demo/compare.mp4) · [See all ten demos](docs/demos.md), including scrolling capture, pinning and backgrounds.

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

The [user guide](docs/guide.md) covers temporary files, editor shortcuts and settings. The [development guide](docs/development.md) covers signing, permissions, tests and the code layout.

## License

[MIT](LICENSE)
