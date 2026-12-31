# Bear PDF

A PDF viewer and editor for Linux and Windows.

## What it does

- **Read:** tabs, page thumbnails, table of contents, find, zoom, print, highlights and notes.
- **Edit:** change a line of text, add text and pictures, draw, shapes, redact.
- **Pages:** reorder, rotate, delete, insert another PDF and extract pages.
- **Forms:** fill in text fields, tick boxes and choices.
- **Sign:** place a picture of your signature.
- Undo and redo, recovery of unsaved work, dark and light themes.

## Build and run

You need a current stable [Rust](https://rustup.rs).

```sh
cargo run --release -- file.pdf
```

On Linux the build also needs the usual windowing development packages, and at run time the
program uses the desktop's file dialogs (XDG portal) and `lp` (CUPS) for printing.

## Limits

- Text is edited one run at a time, usually a line or part of one. Paragraphs do not reflow.
- A file often holds only the letters of a font that it uses. To type any other letter, the
  program offers to write the line in Helvetica.
- Added text is Helvetica and covers Western European letters only.
- Text inside repeated page parts (form objects) cannot be edited.
- A redacted page becomes a picture, so its words can no longer be selected. The rest of the
  file is not searched for the same words.
- Password-protected files cannot be changed.
- The signature is a picture, not a certificate-based digital signature.
- Pages are drawn by a young library; some unusual files may look different than elsewhere.
- Not included yet: text recognition for scans, comparing files, creating form fields,
  adding passwords, compression and batch actions.

## Licences

The fonts in `assets/fonts` carry their own licences beside them.
