# Bear PDF

Read and edit PDFs on Linux, Windows and macOS. A
[phone and tablet preview](docs/MOBILE.md) is available from source for
Android, iPhone and iPad.

## What it does on desktop

- **Marks stay editable:** click a mark to move it, stretch it by its squares or delete it, and
  double-click its words to type over them on the page. New text is typed where it goes. The panel
  at the right holds what the page does not show, such as colour, line width and comments.
- **Read:** tabs, page thumbnails, table of contents, find, zoom, fit, full screen, recent
  files, print, highlights and notes. Ctrl+K finds any command.
  Drag to select text as in a word processor (double-click for a word, triple-click for a line)
  and copy it, with Ctrl+C or a right click. Hold the middle mouse button to drag the page about.
- **Edit:** change a line of text, add text and pictures, draw, shapes, redact.
- **Pages:** reorder, rotate, delete, insert another PDF, extract and split; add page numbers
  or a watermark, crop and change the paper size.
- **Forms:** fill in fields, and make text fields, tick boxes, round buttons and lists.
- **Sign:** place a picture of your signature, or sign with a certificate: a `.p12` or `.pfx`
  file, one Windows or the macOS Keychain holds, a smart card or token, or your git identity's
  SSH key. With none of these, Bear PDF can create one. See whether a file's signatures still hold. Stamp your name, role and the time, with
  an approval status if you like. A click uses a standard size, or by default the size already used in the
  file, so that signers match each other; dragging sets your own.
- **Redline:** revision clouds, strike-outs, comments, callouts, revision marks, a revision
  table and measuring to scale. Each mark records who made it and when.
- **Review:** filter the list of markups, export it as CSV, and publish a flattened copy.
- **In and out:** pages as pictures or text, pictures to a PDF and back out, and see or remove
  the title, author and other details.
- **Scans:** recognise the text of pictured pages, so that it can be found and copied.
- **Whole files:** compare two versions, reduce the size, set or remove a password, and do
  these to many files at once.
- Undo and redo, recovery of unsaved work, dark and light themes.
  Save and Close wait for pending edits, including text in the current form field.
  If a recovered file has no known folder, you choose where to save it.

Everything runs on your computer; no file is sent anywhere. The program connects to GitHub only
when you choose **Help → Check for updates**, and to a time server only when you sign with one
typed in. Press F1 for [help](docs/HELP.md).

## Using toolbar buttons with arrows

Click the icon or name to use the current tool. Click the **arrow on the right** to see
the other choices. Each part lights up separately. For example, choose **Ellipse** from
the **Shape** menu in **Edit**. The next time you click **Shape**, you get the ellipse
tool again.

## Harmful files on desktop

- Scripts, actions and attachments in a file are never run or opened. They stay in the file when
  you save it, so another program may still act on them.
- Links do nothing until you turn on **Settings → Clickable links**. A link to a web address then
  shows the address and asks before your browser opens it.
- Before a file opens, a second copy of Bear PDF reads it with a limit on memory and time. A file
  that fails is refused.
- This is not a sandbox. A flaw that let a file run code would not be contained.

## Install on desktop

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

Windows releases after 0.1.5 use the same self-signed certificate as
Bear Torrent. Windows may still warn that it cannot verify the publisher.
You can compare the certificate with the
[published fingerprint](DEVELOPMENT.md#windows-signing).
This certificate has no effect on how you sign PDF documents.

Installing offers Bear PDF for PDF files but does not change your default program.

To remove it, use **Settings → Apps** on Windows or your software manager on Linux, or move the app to the Bin on macOS. If you
installed from the archive, run `bash integration/uninstall.sh`. Settings are kept.

### Update Bear PDF

Save your work and choose **Help → Check for updates**. You can review the
release notes and cancel a download before installation starts. From 0.1.6,
Bear PDF checks the publisher's signature on the list of downloads and
matches the installer to its SHA-256 checksum. If either check fails,
the update stops. Check the version and publisher fingerprint in **Help →
About Bear PDF**. On Windows, if setup reports a busy file, close Bear PDF
and retry. For portable copies, replace the extracted folder manually.

## Phones and tablets

Open a PDF from Files, Downloads or an email app with **Open with**
or **Share** where offered. Search and zoom, add notes and shapes, arrange
pages, fill in forms and save a copy. The mobile preview supports one
unprotected PDF at a time, up to 32 MiB. Signed documents open read-only.
You can read scans stored as CCITT Group 3 or 4, JBIG2 and JPEG 2000,
as well as documents with Brotli-compressed text or pictures. Some
encodings and large scans exceed the [mobile limits](docs/MOBILE.md#privacy-and-limits).

The reader checks file structure, limits decompression and stops work that
takes too long when it can. Android runs the PDF engine in a separate
process. On iPhone and iPad it shares the app process, so a difficult PDF
can still close the app. Bear PDF never reopens a draft automatically.

See [using the mobile preview](docs/MOBILE.md) for screenshots, supported
features, recovery and limits. The [privacy policy](docs/MOBILE-PRIVACY.md)
and open-source licenses are also available offline under **Help**.
Mobile builds are separate from the desktop
installers. Resizing a desktop window keeps the desktop controls.

## Build from source

See [DEVELOPMENT.md](DEVELOPMENT.md).

## Desktop limits

- Text is edited one run at a time, usually a line or part of one. Paragraphs do not reflow.
- A file often holds only the letters of a font that it uses. To type any other letter, the
  program offers to write the line in Helvetica.
- Added text, stamps, comments, page numbers, watermarks and the revision table are Helvetica,
  or Inter (which is then kept in the file, about 250 KB) for letters Helvetica lacks. That
  covers Latin, Greek and Cyrillic; Chinese, Japanese, Korean, Arabic, Hebrew and Indian
  scripts cannot be typed.
- Text inside repeated page parts (form objects) cannot be edited.
- A redacted page becomes a picture, so its words can no longer be selected. The rest of the
  file is not searched for the same words.
- A protected file is saved with AES-256. It can allow or refuse printing, copying and changes,
  and the limits of a file are kept when it is saved. Readers are asked to keep them; not every
  one does. If you opened a limited file without its second password, saving it keeps the limits
  under a new one that nobody has. A file that opens without a password but limits changes is
  read only until you give its owner password under **Document → Password**.
- A key in Windows, the Keychain, a card or the SSH agent stays there; it is only asked to sign.
  Cards need their PKCS #11 driver (OpenSC and Yubico's are found by themselves).
- A git identity is your git name and address with an SSH key: git's signing key if
  `gpg.format` is `ssh`, else the keys in the SSH agent. A GPG key cannot sign a PDF. Ed25519
  signatures are standard, but some PDF readers cannot check them yet.
- A git identity and a created identity vouch for themselves. Readers show them as unknown
  unless told to trust them. Bear PDF also says when the key is in git's allowed signers file.
- Certificate signatures are made with RSA, P-256, P-384 or Ed25519 keys. A signer is trusted only through an
  authority your computer trusts; whether a certificate has since been withdrawn is not
  checked. Authorities that only some PDF readers list are not known here, and Windows adds
  some of its own only once another program has needed them.
- A time stamp is added only if you type a time server's address when signing. That server
  receives a fingerprint of the signature, never the file.
- Text recognition reads printed English and other Latin-alphabet text, with some mistakes,
  most often in small or faint print. Pages that already have text are left as they are.
- A stamp records who says they signed; only a certificate signature can show it.
- The scale for measuring is saved in the file, and Bear PDF reads it back; other programs
  do not. In a signed or read-only file it lasts until the file is closed.
  If you resize pages by different amounts, set the scale again.
- Comparing finds changed words, inserted and removed pages, and visual changes in scans.
  It compares reduced page images, so very small differences may be missed.
- Pages are drawn by a young library; some unusual files may look different than elsewhere.

## Licences

Bear PDF is free software under the [GNU General Public License, version 3](LICENSE). It comes
without any warranty. If you distribute the program, you must also offer its source code under
the same licence.

The fonts in `assets/fonts` carry their own licences beside them. The text recognition
models in `assets/ocr` are CC BY-SA 4.0; see [their notes](assets/ocr/OCR-MODELS.md).
