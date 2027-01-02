# Code map

## Where to start

| Task | Files and functions |
|---|---|
| Page sizing, visible rows and sidebar focus | `app/canvas/layout.rs`, `app/rows.rs`, `app/side.rs` |
| Pointer redraws and native window recovery | `vendor/eframe/src/native/present.rs`, `vendor/eframe/src/native/glow_integration.rs`, `crates/bear-pdf/tests/presentation.rs` |
| Phone and tablet controls | `mobile/web/layout.js`, `actions.js`, `sheets.js`, `zoom.js` and `mobile.css` |
| Mobile imports, zoom and license panels | `mobile/web/incoming.js`, `detail.js`, `about.js` |
| Mobile packaging and trial records | `tools/mobile_release.py`, `mobile_trial.py`, `check_mobile_android.py`, `mobile/ios/package.py` |
| Mobile document bridge | `mobile/web/document.js`, `crates/bear-pdf-mobile/src/{bridge,lib,files,session}.rs` |
| Mobile compression and scan fixtures | `crates/bear-pdf-mobile/src/session/streams/`, `session/codec_samples.rs` |
| Mobile PDF checks and limits | `crates/bear-pdf-mobile/src/budget.rs`, `budget/memory.rs`, `session/{guard,complexity,streams}.rs`, `core/inspect.rs` |
| Native process and deadlines | Android `PdfService.java`, `PdfWorker.java`, `Watchdog.java` and Apple `DocumentWorker.swift`, `WorkerGate.swift` |
| Native picker and lifecycle | `mobile/android/src/main/java/org/beardesign/pdf/`, `mobile/ios/Sources/` |
| Mobile and desktop visual regression | `mobile/tests/`, `integration/desktop_appearance.py`, `integration/desktop/paint.rs` |
| Add a way of changing a file | `core/edit.rs` `Edit`, then `apply`; a test in `core/tests/` |
| Passwords, signatures, recognition, size, comparison, batches | `core/protect.rs`, `sign.rs`, `verify.rs`, `ocr.rs`, `compress.rs`, `compare.rs`, `batch.rs`; `app/extras.rs`, `sheets.rs`, `panels.rs` |
| Moving, reshaping and retyping marks | `core/editable.rs`, `core/shape.rs`, `app/pick.rs`, `app/typing.rs`, `app/markprops.rs` |
| Help tab, diagnostics log and updates | `docs/HELP.md`, `app/help.rs`, `app/helpview.rs`, `app/diagnostics.rs`, `app/update.rs`, `app/updates.rs` |
| Selecting text by dragging | `core/text.rs` `span`, `app/select.rs` |
| Redline marks, stamps, revision table, flattening | `core/markup.rs`, `revisions.rs`, `publish.rs`; `app/redline.rs` |
| Add a command, menu entry or key | `app/command.rs`, `app/menu.rs` `MENUS`, `app/app.rs` `run` |
| Toolbar buttons and their menus | `app/toolbar.rs` `entries`, `app/widgets/stacked.rs` `SplitButton` |
| Add a tool | `app/tools.rs` `Tool`, `app/canvas.rs` `release`, `app/props.rs` |
| Change what happens after a background job | `app/jobs.rs` `Done`, `app/results.rs` `take_done` |
| Page drawing on screen | `app/canvas.rs`, `app/render_cache.rs`, `core/render.rs` |
| Text finding, selecting and editing | `core/text.rs`, `core/textedit.rs` |
| Colours, sizes and fonts | `assets/tokens.json`, `app/theme.rs` |
| Saving, recovery and undo | `app/jobs.rs` `write_safely`, `app/recovery.rs`, `core/history.rs` |

`core` is `crates/bear-pdf-core/src` and `app` is `crates/bear-pdf/src`.

## Every source file

<!-- files: written by tools/code_map.py -->

| File | What it is |
|---|---|
| `crates/bear-pdf/build.rs` | Puts the program's icon into the Windows executable. |
| `crates/bear-pdf/src/app.rs` | The program's state and what happens to it: commands run and finished jobs taken in. |
| `crates/bear-pdf/src/bars.rs` | The bars round the page: views, tabs, the page's own commands and the status. |
| `crates/bear-pdf/src/bookmarks.rs` | The table of contents at the left, and adding, renaming and removing its bookmarks. |
| `crates/bear-pdf/src/canvas/layout.rs` | Page measurements shared by fitting, scrolling and hit testing. |
| `crates/bear-pdf/src/canvas/pointer_tests.rs` | Exercise cursor changes, clicks and text selection over a page link. |
| `crates/bear-pdf/src/canvas.rs` | The pages themselves, and what the mouse does on them with the tool in hand. |
| `crates/bear-pdf/src/clock.rs` | The computer's own time, as stamps show it and as PDF files write it. |
| `crates/bear-pdf/src/command.rs` | Every command of the program, with its words and keys: menus, buttons and keys all use these. |
| `crates/bear-pdf/src/diagnostics.rs` | A short log of what went wrong, kept on this computer. Only the kind of operation and of |
| `crates/bear-pdf/src/dialogs/review_tests/saving.rs` | Save, close and quit while a form or document edit is pending. |
| `crates/bear-pdf/src/dialogs/review_tests.rs` | Exercises tab lifetimes, pending work and forms with headless egui frames. |
| `crates/bear-pdf/src/dialogs.rs` | The questions and messages that stop the window until they are answered. |
| `crates/bear-pdf/src/doc.rs` | What the window needs to know about one version of a file, read in the background. |
| `crates/bear-pdf/src/exporting.rs` | Writing pages out as pictures or text, and showing what a file says about itself. |
| `crates/bear-pdf/src/extras.rs` | Commands for whole files: recognition, size, passwords, comparison and batches. |
| `crates/bear-pdf/src/find.rs` | The find field: the words looked for, the places found and moving between them. |
| `crates/bear-pdf/src/guard.rs` | Keeps a harmful file out of the window. Before a file is read here, a second copy of the |
| `crates/bear-pdf/src/help.rs` | The help text, read from `docs/HELP.md`: a list of topics, each a few kinds of block. |
| `crates/bear-pdf/src/helpview.rs` | The help tab: its contents and search at the left, the chosen topic beside them. |
| `crates/bear-pdf/src/icons.rs` | The line icons of the views bar, on the design's 16 by 16 grid. |
| `crates/bear-pdf/src/imaging.rs` | Making a file from pictures, and taking the pictures out of the open one. |
| `crates/bear-pdf/src/jobs.rs` | Runs slow work, file dialogs included, away from the window's thread. |
| `crates/bear-pdf/src/keys.rs` | What to sign with: a certificate file, a key or card found on this computer, or a new |
| `crates/bear-pdf/src/links.rs` | Following a link clicked on the page, if the person has turned that on. Another page is |
| `crates/bear-pdf/src/macos.rs` | Receives the files that Finder asks the running program to open. |
| `crates/bear-pdf/src/main.rs` | Starts Bear PDF: opens the window and the files named on the command line. |
| `crates/bear-pdf/src/marking.rs` | The dialogs for page numbers, watermarks, cropping and page size, each with a preview of |
| `crates/bear-pdf/src/markprops.rs` | The panel for a chosen mark: what about it is not changed by dragging or typing. |
| `crates/bear-pdf/src/menu.rs` | The menu bar: every command with its key. |
| `crates/bear-pdf/src/organize.rs` | The Pages view: all pages side by side, to choose, move and drag. |
| `crates/bear-pdf/src/panels.rs` | The panels for new form fields, certificate signatures and the results of a comparison. |
| `crates/bear-pdf/src/pending.rs` | Coordinates field drafts, background edits, saves and closing documents. |
| `crates/bear-pdf/src/pick.rs` | Taking hold of a mark on the page: choosing it, moving it and stretching it. |
| `crates/bear-pdf/src/print/windows.rs` | Prints on Windows: asks for the printer, then sends each page as a picture. |
| `crates/bear-pdf/src/print.rs` | Sends a file to a printer. |
| `crates/bear-pdf/src/progress.rs` | Long work: how far it has got, the person's Cancel, and what there is to open after it. |
| `crates/bear-pdf/src/props.rs` | The panel at the right: what belongs to the tool in hand, the form or the signature. |
| `crates/bear-pdf/src/protecting.rs` | The dialog that sets a password and what it lets a reader do. |
| `crates/bear-pdf/src/recent.rs` | The files opened lately, with the page each was left at. Only their places on this |
| `crates/bear-pdf/src/recovery.rs` | Keeps a copy of unsaved work, to be offered back after a crash. |
| `crates/bear-pdf/src/redline.rs` | The redline tools: who is marking up, stamps, revisions and measuring. |
| `crates/bear-pdf/src/render_cache/tests.rs` | Regression tests for memory, request lifetime and zoom transitions. |
| `crates/bear-pdf/src/render_cache/tiles.rs` | Bounded page tiles in the cropped, rotated coordinates of the PDF renderer. |
| `crates/bear-pdf/src/render_cache.rs` | Draws pages on a thread of its own and keeps the pictures on the graphics card. |
| `crates/bear-pdf/src/results.rs` | Takes in what the background jobs finished: files read, changes made, things saved. |
| `crates/bear-pdf/src/revising.rs` | The dialog that changes the rows of the revision table. |
| `crates/bear-pdf/src/rows/tests.rs` | Compare indexed rows to a full egui layout at deep scroll positions. |
| `crates/bear-pdf/src/rows.rs` | Find visible rows in a variable-height egui scroll area. |
| `crates/bear-pdf/src/search.rs` | Command search (Ctrl+K): every command of the menus, found by its words. |
| `crates/bear-pdf/src/select.rs` | Selecting text by dragging over it, for copying, highlighting and striking out. |
| `crates/bear-pdf/src/sheets.rs` | The dialogs with things to fill in: passwords, file size and batches. |
| `crates/bear-pdf/src/side/tests.rs` | Check when thumbnail controls must remain available outside the clip. |
| `crates/bear-pdf/src/side.rs` | The panel at the left: page pictures, the table of contents and the notes. |
| `crates/bear-pdf/src/splitting.rs` | Splitting the open file into several new ones, by ranges or every so many pages. |
| `crates/bear-pdf/src/start.rs` | What the window shows with no file open: the recent files, then what can be begun. |
| `crates/bear-pdf/src/tab.rs` | One open file: its versions, what has been read from it and where the person is in it. |
| `crates/bear-pdf/src/theme.rs` | The colours, sizes and fonts of the Bear design, read from `assets/tokens.json`. |
| `crates/bear-pdf/src/timeserver.rs` | Asks a time server to stamp a signature. This is done only when an address has been |
| `crates/bear-pdf/src/toolbar/tests.rs` | Exercise split actions and their menus in the page bar with headless egui. |
| `crates/bear-pdf/src/toolbar.rs` | Page bar commands and tool groups with a separate menu on the right. |
| `crates/bear-pdf/src/toolicons.rs` | The line icons of the page bar's buttons, on the design's 16 by 16 grid. |
| `crates/bear-pdf/src/tools.rs` | The views, the tools and what the tool in hand is in the middle of. |
| `crates/bear-pdf/src/typing.rs` | Words typed straight on the page, for new marks and marks already there. |
| `crates/bear-pdf/src/update/fetch.rs` | Reads from GitHub over HTTPS, and from nowhere else. |
| `crates/bear-pdf/src/update/install.rs` | How this copy was installed, and the same way to update it. |
| `crates/bear-pdf/src/update/publisher.rs` | Authenticate the complete checksum file before choosing an installer. |
| `crates/bear-pdf/src/update.rs` | Looks for a newer release and installs it, only when the person asks. |
| `crates/bear-pdf/src/updates/release.rs` | The identity of this build and the release certificate used for updates. |
| `crates/bear-pdf/src/updates/tests.rs` | Exercise the update dialog offline, without running a real installer. |
| `crates/bear-pdf/src/updates.rs` | The window that looks for an update, fetches it and hands over to it. |
| `crates/bear-pdf/src/viewing.rs` | Moving about a file and sizing it on the screen: pages, zoom, fitting and full screen. |
| `crates/bear-pdf/src/widgets/stacked/tests.rs` | Verify what egui actually paints on each half of a split toolbar button. |
| `crates/bear-pdf/src/widgets/stacked.rs` | Toolbar buttons with the label below the icon and optional menu at right. |
| `crates/bear-pdf/src/widgets.rs` | The controls of the Bear design that egui does not have as they are. |
| `crates/bear-pdf/tests/harmful_files.rs` | The built program, asked to try files as the window asks it before reading them. |
| `crates/bear-pdf/tests/presentation.rs` | Check the exact decision used by the desktop renderer before a swap. |
| `crates/bear-pdf-core/src/annotate.rs` | Adds, lists and removes annotations: highlights, notes, drawings and shapes. |
| `crates/bear-pdf-core/src/appearance.rs` | Writes PDF drawing commands: colours, the standard font and self-contained drawings. |
| `crates/bear-pdf-core/src/batch.rs` | One action done to many files, and many files joined into one. |
| `crates/bear-pdf-core/src/certificate.rs` | A signing certificate with the means to sign with its private key. The key is read from a |
| `crates/bear-pdf-core/src/cms_build.rs` | The detached CMS signature that goes inside a PDF. |
| `crates/bear-pdf-core/src/compare.rs` | Finds changes to words, whole pages and the way pages look. |
| `crates/bear-pdf-core/src/compress.rs` | Makes a file smaller: pictures are sampled down and packed harder, and so is the rest. |
| `crates/bear-pdf-core/src/details.rs` | What a file says about itself (its title, author, dates and the like), and removing it. |
| `crates/bear-pdf-core/src/edit.rs` | The one entry point for changing a file: an [`Edit`] applied to its bytes. |
| `crates/bear-pdf-core/src/editable.rs` | Changing marks already in a file. |
| `crates/bear-pdf-core/src/error.rs` | The ways an operation on a PDF can fail, worded for the person using the program. |
| `crates/bear-pdf-core/src/export.rs` | Pages as pictures, and the words of a file as plain text. |
| `crates/bear-pdf-core/src/fields.rs` | Makes new form fields, and takes fields away. |
| `crates/bear-pdf-core/src/forms.rs` | Lists the fields of a form and fills them in. |
| `crates/bear-pdf-core/src/geometry.rs` | Where things are on a page: view coordinates and their link to the file's own coordinates. |
| `crates/bear-pdf-core/src/history.rs` | Holds the versions of an open file for undo, redo and knowing what is unsaved. |
| `crates/bear-pdf-core/src/images.rs` | Turns pictures into PDF image objects. |
| `crates/bear-pdf-core/src/inspect.rs` | Exercises PDF features used by each reader before a document opens. |
| `crates/bear-pdf-core/src/lettering.rs` | Words as they go into a drawing. Western European text uses the standard Helvetica, which |
| `crates/bear-pdf-core/src/lib.rs` | The rules of Bear PDF: reading, drawing and changing PDF files without a window. |
| `crates/bear-pdf-core/src/links.rs` | The links on a page: to a web address, or to another page of the same file. Every other |
| `crates/bear-pdf-core/src/markup.rs` | The drawings of the redline marks: strike-outs, comments, clouds, callouts, stamps, |
| `crates/bear-pdf-core/src/merge.rs` | Adds the pages of another file, with their form fields. |
| `crates/bear-pdf-core/src/ocr.rs` | Reads the words off pages that are pictures, and lays them under the picture as |
| `crates/bear-pdf-core/src/outline.rs` | A file's table of contents (its bookmarks): reading it, and changing one bookmark |
| `crates/bear-pdf-core/src/page_index.rs` | Page order, destinations and annotations for one read of a document. |
| `crates/bear-pdf-core/src/pages.rs` | Changes which pages a file has, in what order and how they are turned. |
| `crates/bear-pdf-core/src/paging.rs` | Cropping pages and putting them on paper of another size. |
| `crates/bear-pdf-core/src/pdf.rs` | Small shared steps on the file's object tree: loading, saving, pages and their entries. |
| `crates/bear-pdf-core/src/pictures.rs` | A file made from pictures, and the pictures taken out of a file. |
| `crates/bear-pdf-core/src/protect.rs` | Passwords: opening a protected file, and protecting one with AES-256. |
| `crates/bear-pdf-core/src/publish.rs` | What leaves the program about its markups: a flattened copy of a file, and the list of |
| `crates/bear-pdf-core/src/redact.rs` | Removes what lies under marked areas, for good. |
| `crates/bear-pdf-core/src/render.rs` | Draws pages into pixels with `hayro`. |
| `crates/bear-pdf-core/src/revisions.rs` | The revision table: one on the drawing, gaining a row for each revision. |
| `crates/bear-pdf-core/src/scale.rs` | The measuring scale, kept in the file so that lengths read the same the next time. |
| `crates/bear-pdf-core/src/shape.rs` | The geometry of a mark: what it covers, where it can be taken hold of, and how it changes |
| `crates/bear-pdf-core/src/sign.rs` | Signs a file with a certificate. The signature is added after the file's own bytes, so |
| `crates/bear-pdf-core/src/split.rs` | Which pages go into each part when one file is split into several. |
| `crates/bear-pdf-core/src/stamping.rs` | Page numbers and watermarks, drawn into the pages. |
| `crates/bear-pdf-core/src/text.rs` | Finds the words on a page and where they are, for search, highlighting and text editing. |
| `crates/bear-pdf-core/src/textedit.rs` | Changes one run of a page's existing text: the letters written by one text command. |
| `crates/bear-pdf-core/src/timestamp.rs` | Time stamps (RFC 3161): a time server's signed word that a signature existed at a time. |
| `crates/bear-pdf-core/src/trust.rs` | Whether a signer's certificate leads to an authority this computer trusts. Whether a |
| `crates/bear-pdf-core/src/verify.rs` | Checks the signatures of a file: whether what was signed is still as it was, who signed |
| `crates/bear-pdf-core/tests/common/mod.rs` | Builds the small files the tests work on. |
| `crates/bear-pdf-core/tests/edits.rs` | Changes files as the program does and reads the results back. |
| `crates/bear-pdf-core/tests/features.rs` | Passwords, compression, new fields, comparison, signatures, text recognition and batches. |
| `crates/bear-pdf-core/tests/form_edits.rs` | Form fields that survive a page edit or become part of a published page. |
| `crates/bear-pdf-core/tests/links.rs` | Which of a file's links are offered, and where they lead. |
| `crates/bear-pdf-core/tests/marks.rs` | Marks can be moved, reshaped and retyped after they are placed. |
| `crates/bear-pdf-core/tests/page_index.rs` | Page order, annotation slots and inspection in an indexed document. |
| `crates/bear-pdf-core/tests/redline.rs` | Redline marks, their authors, the revision table, flattening and the markup list. |
| `crates/bear-pdf-core/tests/select.rs` | Selecting text by dragging, double and triple clicking. |
| `crates/bear-pdf-keys/src/create.rs` | Makes a signing identity for someone who has none: a new key and a certificate it signs |
| `crates/bear-pdf-keys/src/der.rs` | The little DER writing that certificates and public keys made here need. |
| `crates/bear-pdf-keys/src/git.rs` | The person's git identity: their name, address and signing key as git is set up, and the |
| `crates/bear-pdf-keys/src/lib.rs` | Finds the keys a person can sign with that are not in a certificate file: their git |
| `crates/bear-pdf-keys/src/ssh.rs` | SSH keys: what a public key is, the agent that signs with them, key files, and the |
| `crates/bear-pdf-keys/src/store_macos.rs` | The identities in the macOS Keychain, smart cards included. macOS signs, and asks for |
| `crates/bear-pdf-keys/src/store_windows.rs` | The certificates Windows holds for the person, smart cards included. Windows signs, and |
| `crates/bear-pdf-keys/src/token.rs` | Smart cards and tokens, through their PKCS #11 drivers: a library the card's maker or |
| `crates/bear-pdf-keys/tests/signing.rs` | Signing with a made identity and with SSH keys, checked as the window would check it. |
| `crates/bear-pdf-mobile/src/bridge.rs` | Native picker and integration test entry points. |
| `crates/bear-pdf-mobile/src/budget/memory.rs` | Count live allocations across all Rust threads, including short peaks. |
| `crates/bear-pdf-mobile/src/budget.rs` | One deadline and a live Rust allocation budget for the serial PDF worker. |
| `crates/bear-pdf-mobile/src/files.rs` | Private import, export and recovery paths supplied only by the native hosts. |
| `crates/bear-pdf-mobile/src/lib.rs` | Serial document service shared by the Android and Apple hosts. |
| `crates/bear-pdf-mobile/src/session/changes.rs` | Turns validated touch controls and form choices into PDF edits. |
| `crates/bear-pdf-mobile/src/session/codec_samples.rs` | Exercise scanned pages through the same mobile commands as the native hosts. |
| `crates/bear-pdf-mobile/src/session/complexity/tests.rs` | Checks structural limits on small PDFs and ordinary page trees. |
| `crates/bear-pdf-mobile/src/session/complexity.rs` | Bounds mobile PDF structure before parsing and again on resolved objects. |
| `crates/bear-pdf-mobile/src/session/guard.rs` | Preflight untrusted files before creating a renderer or changing state. |
| `crates/bear-pdf-mobile/src/session/streams/brotli.rs` | Decode Brotli in bounded increments without external dictionaries. |
| `crates/bear-pdf-mobile/src/session/streams/fax.rs` | Strict Group 3 and Group 4 decoding into a fixed-size one-bit surface. |
| `crates/bear-pdf-mobile/src/session/streams/flate.rs` | Decode complete PDF zlib streams with bounded input and output steps. |
| `crates/bear-pdf-mobile/src/session/streams/inline/tests.rs` | Exercise the same display-copy preparation used before rendering. |
| `crates/bear-pdf-mobile/src/session/streams/inline.rs` | Inspect the same inline images the renderer encounters in each drawing |
| `crates/bear-pdf-mobile/src/session/streams/jbig2.rs` | Decode embedded JBIG2 pages with one bounded global cache per document. |
| `crates/bear-pdf-mobile/src/session/streams/jpx/header.rs` | Check JPEG 2000 image geometry and container framing before allocating planes. |
| `crates/bear-pdf-mobile/src/session/streams/jpx.rs` | Limit JPEG 2000 before converting the display copy to raw samples. |
| `crates/bear-pdf-mobile/src/session/streams/lzw.rs` | Decode complete PDF LZW streams within the mobile worker's budget. |
| `crates/bear-pdf-mobile/src/session/streams/pipeline.rs` | Decode each stage once and charge intermediate results as well as output. |
| `crates/bear-pdf-mobile/src/session/streams/predict.rs` | Undo row differencing in place after Flate, LZW or Brotli decompression. |
| `crates/bear-pdf-mobile/src/session/streams/simple.rs` | Strict byte filters shared by standalone streams and inline images. |
| `crates/bear-pdf-mobile/src/session/streams/tests.rs` | Use small ordinary streams with reduced limits to exercise both budgets. |
| `crates/bear-pdf-mobile/src/session/streams.rs` | Build a bounded display copy. Keep original filters in saved revisions. |
| `crates/bear-pdf-mobile/src/session/tests.rs` | Exercises real PDFs through the same operations used by both mobile hosts. |
| `crates/bear-pdf-mobile/src/session/versions.rs` | Bounds undo memory and remembers each revision’s last page. |
| `crates/bear-pdf-mobile/src/session/view/tests.rs` | Check viewport alignment, raster limits and work on scanned pages. |
| `crates/bear-pdf-mobile/src/session/view.rs` | Produces page images, text, annotations and page-local form controls. |
| `crates/bear-pdf-mobile/src/session.rs` | Routes commands for one open document through the shared PDF engine. |
| `crates/bear-pdf-mobile/src/tests.rs` | Exercises the native host contract with real PDF files and recovery folders. |
| `tools/check_mobile_android.py` | Verify the signed APK or Play upload from a local, tagged mobile build. |
| `tools/check_release.py` | Check desktop release versions, links, package names and optional assets. |
| `tools/code_map.py` | Writes the file list of docs/CODE-MAP.md from each source file's own first sentence. |
| `tools/mobile_assets.py` | Prepare the offline UI from Bear PDF fonts and design values. |
| `tools/mobile_notices.py` | Package offline licenses from Bear PDF and its locked mobile crates. |
| `tools/mobile_release.py` | Build signed mobile artifacts locally from exact tags. Never upload. |
| `tools/mobile_trial.py` | Collect private, build-specific mobile test evidence before promotion. |
