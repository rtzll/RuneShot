# Using RuneShot

RuneShot runs in the menu bar. Click its icon to open the capture window, or right-click for commands, settings and Quit. Closing the window with **⌘W** keeps the global shortcuts active.

## Capture

Press and release the [capture shortcut](../README.md#capture-shortcuts) before dragging. **Control + Shift + 4** captures on release. In adjustable mode (**Control + Shift + 8**), drag inside the selection to move it or drag a corner to resize it. Arrow keys move one display point. Hold Shift to move ten. Press Return or click **Capture** to finish. Escape or a right-click cancels.

**Control + Shift + 7** repeats the last successful area in this session. With no previous area, it starts a quick selection. Window, text and full-screen captures leave that area unchanged.

Choose a delay of 3, 5 or 10 seconds in the capture window to give yourself time to open a menu. To try the editor without taking a screenshot, click **Edit sample**, drag on the sample to crop it, drop a PNG or JPEG, open one with **⌘O** or paste an image with **⌘V**.

## Previews

The newest preview appears closest to your chosen corner on the display under the pointer. The stack hides during a capture and while the editor has focus. Cancelling restores it.

- **Space** enlarges the preview under the pointer. Release Space or move away to close it.
- **Copy** puts the full-resolution image on the clipboard. **Copy Text** is the framed T. If recognition finds no readable text, the preview stays and your clipboard is unchanged.
- **Save** writes a timestamped PNG. If the name is taken, RuneShot adds a number. The preview slides away after a successful save and remains available if the save fails.
- **Drag** a preview into Finder or any app that accepts image or PNG file drops. Press Escape or release over an unsupported destination to keep the preview. Dragging leaves the clipboard and save folder alone.
- **Click** a preview to edit it. Changed images return to the stack in their original positions when you close the editor. Edits are visible in previews and drag files.
- **×** dismisses one preview. Keep the pointer still to dismiss several in succession. Right-click the menu bar icon for **Dismiss All Previews**.

## Edit

Choose a tool and drag on the image. Hold Option when starting a drag to draw an overlapping region.

| Key | Tool |
| --- | --- |
| A / B / O | Arrow, box or oval |
| P / C | Freehand pen or crop |
| H | Highlight in the chosen color |
| S | Spotlight one or more areas |
| X / R | Pixelate or redact |

With a region tool active, hover over a box, oval, highlight, spotlight, mosaic or redaction to see its handles. Drag inside to move it or drag a corner to resize it. Click to select, then use the arrow keys to move one image pixel or Shift and the arrow keys to move ten. Delete removes a selected region. Escape cancels a drag or clears the selection.

| Shortcut | Action |
| --- | --- |
| ⌘Z / ⇧⌘Z | Undo or redo |
| ⌘C / ⇧⌘C | Copy the image or its recognized text |
| ⌘S | Save a PNG with a choice of destination |
| ← / → | Switch images when no region is selected |
| ⌘N | Return to capture |
| ⌘, | Open settings |

Text recognition runs on the flattened edit, including crops and redactions. The first request may take longer while Vision initializes. Selection handles stay out of exported images. The editor accepts up to 8192 pixels per side. The clipboard has a 32 MiB PNG limit. Use Save for larger exports.

## Settings

- **Preview position** chooses any corner. Changes take effect immediately.
- **Auto-dismiss previews** is off by default. When enabled, each preview stays for 12 seconds. Hovering pauses the timer and moving away gives it another 10 seconds.
- **Launch at login** starts the signed app in the menu bar on macOS 13 or later. It's off by default. Choose **Review** if macOS requires approval in Login Items.
- **Save location** defaults to `~/Pictures/RuneShot`. Choose **Change** to pick another folder or use the reset arrow. The editor's save dialog starts in this folder.

## Files and privacy

The seventh image evicts the oldest one, including unsaved edits. Quitting clears the session. A redaction covers pixels in the exported image while the original stays editable in the current session. Pixelation can leave information visible. Check the exported image before sharing.

RuneShot removes the temporary capture file after loading it. A drag creates a PNG in a private temporary directory. Cancellation removes it immediately. After a successful drop the file remains available for ten minutes or until you quit, whichever comes first. If the destination links to files, use **Save** to create a permanent copy.
