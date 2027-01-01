# Bear PDF on phones and tablets

The mobile edition runs on ARM64 Android phones and tablets, iPhone and
iPad. It is a preview for people who build from source. There is no mobile
store release yet. See the [Android](../mobile/android/README.md) and
[iPhone and iPad](../mobile/ios/README.md) build instructions.

## Open a document

Tap **Open PDF** and choose a file in the system picker. Bear PDF opens one
document at a time. Choose **More → Open PDF** to switch files.

Choose an unprotected PDF up to 32 MiB and 500 pages. Files with
detected digital signatures open for reading only. Use the desktop app for protected
documents, signing, redaction, editing existing text, creating fields,
recognising scans, printing, file comparison and batch work.

You can also send a PDF to Bear PDF from another app. On Android select
**Open with** or **Share** and choose Bear PDF. On iPhone and iPad use
**Open in Bear PDF** where Files or another app offers it. Bear PDF waits
for you to finish an open dialog or recovery decision. If another document
is already open, choose to keep it or switch. Save any changes before
switching. If several PDFs arrive, only the latest offer is kept.

You can choose Google Drive, OneDrive or iCloud Drive when the provider
appears in your system picker. Download a local copy before going offline.
If access expires, open the picker again to grant access. On Android,
Back can cancel a provider transfer. A provider may still finish writing
a partial copy after cancellation. Check the destination before retrying.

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

After you zoom or pan, Bear PDF redraws visible details when it can.
The original page stays visible while you move. Low memory can disable
sharper previews and nearby page caching for the current file. An
already blurry scan may have no more detail to show.

With a keyboard, Ctrl or Command and 0 fits the page. Page Up and Page
Down change pages. F1 opens Help. With TalkBack or VoiceOver you can use
**Read → Page text** for selectable words. Scanned pages without text
still require recognition in the desktop app.

## Make and save changes

Tap the right arrow on a tool to see its choices. Tap its name to repeat
the last choice. If space is tight, look under **Tools** for the whole
button. In **Edit**, choose a shape or highlight and tap two opposite
corners. For text or a note, tap once where it belongs, enter your words
and choose **Apply**. Choose **Pan** to leave the tool.

An asterisk beside the filename means changes are unsaved. Use **More →
Undo** or **Redo** to move through recent changes. History holds up to
24 undo steps within a 64 MiB budget for document versions.

For placement without tapping a precise spot, select a mark, open
**More** and choose **Place** for that tool. Enter the distance from
the left and top as percentages. Repeat for the second corner if needed.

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

See **Help → Privacy policy** or the [online policy](MOBILE-PRIVACY.md).
**Help → Open-source licenses** lists the components and source addresses.

PDF work runs locally. A file provider you select may sync with its cloud
service. The app does not open links, run scripts or execute embedded
actions. These may still be present in exported files.

Bear PDF checks the document before showing it. To protect the reader it
can refuse even a valid PDF. For example, a small download may contain
large compressed images. Use the desktop edition for a trusted document
that exceeds mobile limits.

| What the reader checks | Mobile limit |
|---|---|
| Document | 32 MiB and 500 pages |
| Structure | 30,000 objects, 300,000 values and 32 levels of nesting |
| Streams | 16 MiB per decoded data stream, 64 MiB across checked streams and image estimates |
| Embedded images | 12 million pixels per image, up to 16,384 pixels per side |
| Page previews | About 2 million pixels and up to 2,048 pixels per side |

### Scans and compressed pages

The reader can open black-and-white scans stored as CCITT Group 3,
CCITT Group 4 or JBIG2, including scans that share a JBIG2 dictionary.
It also reads JPEG, common JPEG 2000 images, and Brotli-compressed text,
graphics and images. These are ways of storing content inside a PDF.
You can open the PDF directly without converting it first.

The reader checks the size and structure of the images before display.
A page and its thumbnail use the same checked copy. For a large JPEG 2000
image, the reader can request a smaller preview. Saving a rotation or
annotation keeps the compressed scan in the document at its original
resolution. If a new PDF fails these checks, the open document and its
undo history stay in place.

Some valid files can still exceed these limits.

- The reader checks up to four compression steps per stream. Each
  intermediate result counts toward the document limit.
- JPEG 2000 images with transparency, masks, palettes, custom colour
  profiles or multiple layers may require the desktop edition.
- The reader declines incomplete scans, unknown filters, oversized Brotli
  windows and Brotli-compressed internal indexes or object lists.
- Small pictures embedded directly in page drawing instructions use a
  narrower set of encodings. Complex inline images can prevent opening.

### If processing stops

The reader checks progress against a 12-second processing limit. Both
platforms also have a 15-second timer for a native job. Time in the system
picker does not count. A failed command is never retried automatically.

- **Android** runs the PDF engine in a dedicated process. Exceeding its
  256 MiB Rust allocation limit or the timer can stop that process. The
  reader can restart it. Both processes have the same app permissions.
- **iPhone and iPad** run the worker inside the app. The reader checks
  available memory and the same Rust budget at intervals. If a job times
  out, the reader ignores its late reply. Wait for it to finish and tap
  **Restart reader**. An operation may have finished in the meantime.
  Check your document before making the same edit again. If the worker
  stays stuck, close the app and reopen it.

If a timeout interrupts text entry and the interface is still running,
select and copy the text on the restart screen. Check the reopened
document before applying it again. This text is only in memory.

These checks reduce risk. They cannot prevent every crash or measure all
memory used by the device. A PDF that opens successfully can still contain
harmful content.

### If recovery stops

Bear PDF waits for you to choose **Recover unsaved changes**. If recovery
fails or the app closes before the first page displays, the app sets that
draft aside. Tap **Save draft without opening** to keep its exact bytes
without asking the reader to parse it again. Treat the exported copy as
untrusted. Saving the copy does not remove potentially harmful content.

The private draft stays in place until you choose **Discard recovery
copy** and confirm deletion. Confirm you have any copy you need first.
