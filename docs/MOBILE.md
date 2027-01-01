# Bear PDF on phones and tablets

The mobile edition runs on ARM64 Android phones and tablets, iPhone and
iPad. It is a preview for people who build from source. There is no mobile
store release yet. See the [Android](../mobile/android/README.md) and
[iPhone and iPad](../mobile/ios/README.md) build instructions.

## Open a document

Tap **Open PDF** and choose a file in the system picker. Bear PDF opens one
document at a time. Choose **More → Open PDF** to switch files.

The app accepts unprotected PDFs up to 32 MiB. It opens files with detected
digital signatures for reading only. Use the desktop app for protected
documents, signing, redaction, editing existing text, creating fields,
recognising scans, printing, file comparison and batch work.

## Find your way around

The current view has a blue line. Its name and position stay consistent
as you turn the device, change the text size or use split screen.

| View | What you can do |
|---|---|
| Read | Find words, see the text or annotations on a page and zoom. Search results take you to the matching page. |
| Edit | Add text, notes, rectangles, ellipses and highlights. |
| Pages | Rotate a page, move it earlier or later, or delete it after confirming. |
| Forms | Fill in an existing field on the current page. Choose **Apply** to keep the value. |

![Phone with the Edit tools](../mobile/tests/previews/bottom-dark.png)

- On a phone, tap a view along the bottom. With large text, **Views**
  holds any names that need more room.
- On a tablet, look for the rail on the left. In a wide window, the button
  beside the filename shows or hides page thumbnails.
- In a short window, tap the view name in the header. The tools move to
  the bottom. **More → Page** lets you go to any page.
- Tap the page number to jump or use the arrows. Pinch the page to zoom.
  **More → Zoom** also offers zoom steps, fit to page and fit to width.
- Open **More → Theme** to choose Light, Dark or System. The colours of
  the document stay the same. Open **More → Help** for offline help.

![Tablet with page thumbnails](../mobile/tests/previews/wide-light.png)

## Make and save changes

Tap the right arrow on a tool to see its choices. Tap its name to repeat
the last choice. If space is tight, look under **Tools** for the whole
button. In **Edit**, choose a shape or highlight and tap two opposite
corners. For text or a note, tap once where it belongs, enter your words
and choose **Apply**. Choose **Pan** to leave the tool.

An asterisk beside the filename means changes are unsaved. Use **More →
Undo** or **Redo** to move through recent changes. History holds up to
24 undo steps within a 64 MiB budget for document versions.

Choose **More → Save a copy** and give the new PDF its own name or location.
The app leaves the source file in place. The system provider controls the
destination. A cancelled or failed save leaves your changes unsaved. Check
the destination after a provider error, as an incomplete copy may remain.

The app keeps a private recovery copy after an edit is applied. If the
system stops the app, choose **Recover unsaved changes** at the next
start and save a copy. Unapplied input and undo history do not survive a
restart. Saving successfully or explicitly discarding changes clears the
recovery copy. If recovery fails, save a copy before leaving.

## Privacy and limits

PDF work runs locally. A file provider you select may sync with its cloud
service. The app does not open links, run scripts or execute embedded
actions. These may still be present in exported files.

The phone and tablet apps check file size, inspect the PDF and limit page
image size to 2 million pixels and 2048 pixels per side. Inspection runs
on a worker in the app's own process. The desktop helper's separate process,
memory ceiling and timeout are unavailable here. A difficult or damaged PDF
can still exhaust memory or interrupt the app.
