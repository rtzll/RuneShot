# Using RuneShot

RuneShot runs in the menu bar. Click its icon to open the capture window, or right-click for commands, settings and Quit. Closing the window with **⌘W** keeps the global shortcuts active.

[Watch ten short demos](demos.md) or right-click an image in the editor for text, comparison and background actions.

## Capture

On macOS 14 and later, RuneShot freezes the scene before you select an area or text. The loupe enlarges pixels around the crosshair. The capture uses the frozen frame, so moving content stays where you saw it. On older systems RuneShot selects against the live screen.

Press and release the [capture shortcut](../README.md#capture-shortcuts) before dragging. **Control + Shift + 4** captures on release. In adjustable mode (**Control + Shift + 8**), drag inside the selection to move it or drag a corner to resize it. Arrow keys move one display point. Hold Shift to move ten. Press Return or click **Capture** to finish. Escape or a right-click cancels.

**Control + Shift + 7** repeats the last successful area in this session. With no previous area, it starts a quick selection. Window, text and full-screen captures leave that area unchanged.

Choose a delay of 3, 5 or 10 seconds in the capture window to give yourself time to open a menu. To try the editor without taking a screenshot, click **Edit sample**, drag on the sample to crop it, drop a PNG or JPEG, open one with **⌘O** or paste an image with **⌘V**.

### Scrolling capture

On macOS 14 or later, press **⌃⇧0**, then select a scrollable region. Scroll down slowly. Leave a generous overlap between views and keep the window still. If the height stops increasing and you see **No match**, scroll back until the views overlap. Repeating patterns, animations and large jumps can prevent a match.

Click **Done** or press the shortcut again to finish. The **×** on the control bar cancels. RuneShot keeps the last matched image when it reaches 8192 pixels in height or the 90-second session ends. Check the seams before sharing.

## Previews

The newest preview appears closest to your chosen corner on the display under the pointer. The stack hides during a capture and while the editor has focus. Cancelling restores it.

- **Space** enlarges the preview under the pointer. Release Space or move away to close it.
- **P** while hovering pins the image as a floating reference. Drag to move it or use the lower-right handle to resize. Hold Option while scrolling over it to adjust opacity. **×** closes the pin. Pins hide during capture.
- **Copy** puts the full-resolution image on the clipboard. **Option-click Copy** to keep the preview after copying. **Copy Text** is the framed T. If recognition finds no readable text, the preview stays and your clipboard is unchanged.
- **Save** writes a timestamped PNG. If the name is taken, RuneShot adds a number. The preview slides away after a successful save and remains available if the save fails.
- **Drag** a preview into Finder or any app that accepts image or PNG file drops. Press Escape or release over an unsupported destination to keep the preview. Dragging leaves the clipboard and save folder alone.
- **Click** a preview to edit it. Changed images return to the stack in their original positions when you close the editor. Edits are visible in previews and drag files.
- **×** dismisses one preview. Keep the pointer still to dismiss several in succession. Right-click the menu bar icon for **Dismiss All Previews**.

Press **⌃⇧9** to restore the most recently dismissed preview. Repeat to go back through dismissals while the images remain in the six-image session.

### Work with several screenshots

**⌘-click** the body of each preview in order. Click with ⌘ again to deselect one. Drag any selected image to deliver separate PNGs in that order. The badge shows the count. The destination app decides how it handles multiple files.

To make one image, hover over a selected preview and choose **Combine**. Click the layout control to cycle through Vertical, Across and Grid. Shift-click it to adjust the gap in 8 px increments from 0 to 32. Option-click it for a transparent, white or charcoal background. The result occupies a new history slot. Source pixels retain their original resolution.

## Edit

Pinch to zoom around the pointer and scroll to pan. Double-click to switch between the fitted view and actual pixels. Zoom does not change the export dimensions.

RuneShot remembers your last tool and each tool’s color and thickness. Hold Option when starting a drag to draw an overlapping region.

| Key | Tool |
| --- | --- |
| A / B / O | Arrow, box or oval |
| N | Click to add a numbered step. Deleting a step renumbers the rest |
| T | Click to type a label. Toggle its background with Aa, press Return to finish or double-click to edit |
| P / C | Freehand pen or crop |
| H | Highlight in the chosen color |
| S | Spotlight one or more areas |
| X / R | Pixelate or redact |

Drag an arrow by the shaft to move it or drag either endpoint to aim it. Text labels and numbers move as a unit. Guides align nearby edges and centers as you drag. Hold Control to move freely. Arrows and redactions move freely by default.

With a region tool active, hover over a box, oval, highlight, spotlight, mosaic or redaction to see its handles. Drag inside to move it or drag a corner to resize it. Click to select, then use the arrow keys to move one image pixel or Shift and the arrow keys to move ten. Delete removes a selected region. Escape cancels a drag or clears the selection.

| Shortcut | Action |
| --- | --- |
| ⌘Z / ⇧⌘Z | Undo or redo |
| ⌘C / ⇧⌘C | Copy the image or its recognized text |
| L | Select recognized words and review suggested redactions |
| ⇧⌘M | Copy selected words or all recognized text as a Markdown code block |
| V | Compare with an earlier capture |
| D | Frame a copy with a background |
| ⌘S | Save a PNG with a choice of destination |
| ← / → | Switch images when no region is selected |
| ⌘N | Return to capture |
| ⌘, | Open settings |

Text recognition runs on the flattened edit, including crops and redactions. The first request may take longer while Vision initializes. Selection handles stay out of exported images. The editor accepts up to 8192 pixels per side. The clipboard has a 32 MiB PNG limit. Use Save for larger exports.

### Select text and review sensitive details

Press **L** or Option-click **Copy Text** in the editor. Drag through the underlined words, then press **⌘C** to copy or **⌘A** to select all. **⇧⌘M** adds a Markdown code fence long enough to contain backticks in the text. Escape leaves text selection.

Orange highlights flag possible email addresses, long numbers and some common credential formats. They are suggestions only. Review them and click **Redact suggested** to apply solid covers. You can adjust each cover and undo the group with **⌘Z**. OCR can miss, misread or split words. Check the entire exported image before sharing.

### Compare and present

For a before-and-after view, capture an area, change what’s on screen and repeat the area with **⌃⇧7**. Open the newer image and press **V**. The comparison uses the nearest older image with the same area and dimensions. For images without an area, it matches dimensions. Drag to reveal the older image on the left. **V** or **Escape** exits. The divider stays out of exports.

Press **D** to frame the image. Choose a background, click the padding size to change it, and toggle **Corners** and **Shadow**. **Create copy** opens a new flattened image in the editor. Save or copy it as usual. The original remains editable while it’s in history.

## Settings

- **Preview position** chooses any corner. Changes take effect immediately.
- **Auto-dismiss previews** is off by default. When enabled, each preview stays for 12 seconds. Hovering pauses the timer and moving away gives it another 10 seconds.
- **Launch at login** starts the signed app in the menu bar on macOS 13 or later. It's off by default. Choose **Review** if macOS requires approval in Login Items.
- **Save location** defaults to `~/Pictures/RuneShot`. Choose **Change** to pick another folder or use the reset arrow. The editor's save dialog starts in this folder.
- **Keyboard shortcuts** lists the eight global actions. Click a shortcut and press a new combination. Escape cancels. Delete restores the default. If the combination is unavailable, the old shortcut stays active.
- **Local history** is off by default. Choose 1, 7 or 30 days to keep up to six flattened captures on disk. Open **Recent** to resume after relaunch. Selecting **Off** clears the history files, leaving manually saved PNGs alone.

## Files and privacy

The seventh image evicts the oldest one, including unsaved edits. Quitting clears the session. A redaction covers pixels in the exported image while the original stays editable in the current session. Pixelation can leave information visible. Check the exported image before sharing.

With local history enabled, RuneShot writes captures to `~/Library/Application Support/RuneShot/History` before you edit them. A completed edit replaces that capture’s PNG in the background. The original may still be on disk until the write finishes. The archive excludes undo steps, imported files and clipboard images. Expiration runs at startup, after writes and every 15 minutes while running. Keep local history off if you do not want automatic disk copies.

RuneShot removes the temporary capture file after loading it. A drag creates a PNG in a private temporary directory. Cancellation removes it immediately. After a successful drop the file remains available for ten minutes or until you quit, whichever comes first. If the destination links to files, use **Save** to create a permanent copy.
