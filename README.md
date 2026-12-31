# Bear PDF

A PDF viewer and editor for Linux, Windows and macOS.

## What it does

- **Read:** tabs, page thumbnails, table of contents, find, zoom, print, highlights and notes.
- **Edit:** change a line of text, add text and pictures, draw, shapes, redact.
- **Pages:** reorder, rotate, delete, insert another PDF and extract pages.
- **Forms:** fill in text fields, tick boxes and choices.
- **Sign:** place a picture of your signature.
- Undo and redo, recovery of unsaved work, dark and light themes.

## Install

Download from [the latest release](https://github.com/xTheBearx/bear-pdf/releases/latest).
Choose **x64** for Intel or AMD processors and **ARM64** for ARM processors.

| System | Download | How to install |
|---|---|---|
| Windows 10 or 11 | Setup (`.exe`) | Open it. You don't need administrator rights. |
| Ubuntu 22.04+, Debian 12+, Mint 21+ | DEB | Open it in your software installer. |
| Fedora | RPM | Open it in your software installer. |
| Other Linux with glibc 2.35+ | `.tar.gz` | Extract it, then run `bash integration/install.sh bear-pdf`. |
| macOS 11+ | DMG | Open it and drag Bear PDF to Applications. |

Apple has not notarised the Mac app, so the first time you open it, allow it under
**System Settings → Privacy & Security → Open Anyway**.

For a portable Windows copy, extract the ZIP and open `bear-pdf.exe`.

Installing offers Bear PDF for PDF files but does not change your default program.

To remove it, use **Settings → Apps** on Windows or your software manager on Linux, or move the app to the Bin on macOS. If you
installed from the archive, run `bash integration/uninstall.sh`. Settings are kept.

## Build from source

See [DEVELOPMENT.md](DEVELOPMENT.md).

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
