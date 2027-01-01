# Bear PDF help

## Start here

The things people do most.

### Keys and mouse

| To | Do this |
|---|---|
| Open a file | `Ctrl+O`, or drop it on the window |
| Save | `Ctrl+S` |
| Find text | `Ctrl+F`, then Enter for the next place, `Shift+Enter` for the one before |
| Select and copy | drag over the words, then `Ctrl+C` or right click |
| Zoom the pages, or the help text | `Ctrl` and the mouse wheel |
| Drag the page about | hold the middle mouse button |
| Undo | `Ctrl+Z` |

### Mark up a drawing

1. Open the **Redline** view.
2. Pick **Mark**, **Note** or **Stamp**, then click or drag on the page.
3. Click a mark to move it. Double-click its words to type over them.
4. Save with `Ctrl+S`.

## Toolbar buttons with arrows

The icon and name on the left run the current command. The arrow on the right opens
its menu. Each part lights up separately. A selected tool stays blue while you browse.
Choose an item to use it now and make it the command on the left.

- **Edit** has **Text** and **Shape**. For example, choose **Rectangle** from the
  **Shape** menu. After using another tool, click the **Shape** icon or name to
  draw rectangles again.
- **Pages** has **Rotate** and **Move**. On the first page, **Move page earlier**
  is greyed out. Use the arrow to choose **Move page later** if there is another page.
- **Forms** has **New field**. **Redline** has **Mark**, **Note** and **Revision**.

Use `Tab` to reach each available part and `Enter` or `Space` to activate it.
In the menu, use the up and down arrows to move and `Enter` to choose. Press `Esc`
to close the menu and return to the arrow without changing tools.

## Reading

- Drag to select text. A double click takes a word, a triple click a line.
- `Ctrl+K` finds any command by name. `?` shows every key.
- Right click a page picture to rotate, delete or extract, or a tab to close it or the others.
- **Aa** beside the find field tells capitals apart.
- To go to a page, type its number in the status bar. **Fit width** and **Fit page** beside it size
  the pages to the window.
- `F11` shows the pages full screen. `Esc` comes back.
- The **Contents** panel lists the bookmarks. **Bookmark this page** adds one; right click one to
  rename or remove it.
- **View → Two pages side by side** lays the pages in pairs. **View → Rotate view** turns them to
  look at, and leaves the file as it is. At high zoom, going to a page brings that side of the
  pair into view. Drag on either page to select its text.
- The files opened lately are listed when no file is open, and each opens at the page you left it
  on. Only their places are kept. **Clear list** empties it; **Settings → Remember recent files**
  switches it off.
- Links are off to begin with. Turn on **Settings → Clickable links**, then click one with
  **Select**. A web address is shown first, and opens in your browser only when you say so.
- **Highlight** marks the words you drag over. **Add note** puts a sticky note where you click.
- The panel at the left shows the pages, the contents list, the markups and the changes.
- A file is tried before it opens. One that would take too much memory or time, or break the
  reader, is refused. Large files take a few seconds to try.

### Saving and recovery

If you press **Save** or close a tab while an edit is finishing, Bear PDF waits for the edit.
**Save** in the close prompt closes the tab after the write succeeds. Cancelling or a failed
write leaves the tab open. **Close other tabs** keeps tabs with pending or unsaved work open.

After a crash, choose **Recover** to open the saved working copies. If an older copy has only
a file name, Bear PDF asks where to save it. Choose the original folder or a new location.

## Editing text and pictures

Open the **Edit** view.

- **Edit text:** click a line, change it in the panel, and apply. Paragraphs do not reflow. A font often
  holds only the letters the file already uses; Bear PDF offers a built-in font for the others.
- **Add text:** click where it goes and type on the page. Click elsewhere to place it.
- **Image:** choose a picture, then drag out its place.
- Added text and pictures can be moved and changed later, and others can remove them.
  **Document → Export → Publish flattened copy** fixes them, and filled fields, in place.

## Marking up drawings

The **Redline** view has revision clouds, strike-outs, arrows, comments, callouts, stamps,
revision marks, a revision table and measuring.

- Type your name in the panel first, so that each mark says who made it.
- Click or drag a mark to move it. Drag its squares to change its size or ends.
- Press `Delete` to remove the chosen mark.
- While typing on the page, click elsewhere or press `Ctrl+Enter` to keep the words; Esc drops them.
- To measure, set the scale of the drawing first. The scale is saved with the file.
  Resizing all pages by the same factor adjusts the scale. If pages change by different
  factors, set the scale again before measuring.
- **Edit the table…**, beside the revision table tool, changes or removes rows.

## Pages

The **Pages** view shows every page. Choose pages, then rotate, move, delete or extract them.
Extracting or splitting keeps form fields on the pages you include. A field shared by several
pages keeps its value if any of its boxes remain.
**Insert file** in the Document menu adds another PDF.
Drag a page to move it; when several are chosen, they move together.

**Split file** in the Document menu writes new files, one for every so many pages or one for each
range, such as `1-3, 4-6, 9`. To join files, choose **Do to many files**, then **Join into one
file**; the arrows set the order.

### Numbers, watermarks and paper

**Document → Add to pages** adds **Page numbers** or a **Watermark**, **Crop pages** and changes
the **Page size**, for all pages or the chosen ones. Each shows the page as it will be. Cropping only
hides what is outside; to remove it, use **Redact**. Undo takes any of these back.

## Redaction

1. In the **Edit** view choose **Redact** and drag over what must go.
2. Press **Redact** in the panel.

What is under the black is removed from the file, and each such page becomes a picture. The rest of
the file is not searched for the same words.

## Forms and signing

- In **Forms**, fill in fields in the panel or drag a box on the page to add a field.
  Save, Close and switching tabs finish the field you are typing in. If the change fails, the
  text stays in the panel so you can correct it.
- If two choices have the same label, Bear PDF shows their option numbers in the list.
  The page shows the original label and the file stores the selected option’s value.
- Publishing turns fields into fixed page content, including ticks in selected boxes.
- **Sign** view: place a picture of your signature, or sign with a certificate.
- Under **Certificate signature**, choose **Certificate file**, or **Keys and cards** for the
  certificates your computer or smart card holds and your git identity's SSH keys. A card asks
  for its PIN; Windows and macOS ask in their own windows. PINs and passwords are not saved.
- With nothing to sign with, choose **Create an identity**. It makes a password-protected `.p12`
  file. Keep the file and its password; others see the signature as from an unknown signer.
- A GPG key cannot sign a PDF. With git set to use one, keys in the SSH agent are offered.
- A stamp says who signed; only a certificate signature can show it. Stamp before you sign with a
  certificate. Changing a signed file makes its signatures invalid, and Bear PDF asks first.
- The Sign view says whether each signer's certificate comes from an authority your computer
  trusts. Whether a certificate has since been withdrawn is not checked.
- To have a signature stamped with the time, type a time server's address under **Time server**.
  It receives a fingerprint of the signature, not the file. Left empty, nothing is sent.

## Scans

**Recognise text (OCR)** in the Document menu reads pages that are pictures, so their words can be
found and copied. It reads printed English and other Latin-alphabet text, with some mistakes.

## Whole files

The **Document** menu compares two versions, reduces the size, and sets or removes a password.
The changes list includes added and removed pages even when the pages are blank or scanned.
The comparison looks at reduced page images, so it can miss very fine visual changes.

**Do to many files** in the File menu runs a batch and leaves the original files in place.

To limit what a reader may do, untick **Allow printing**, **Allow copying** or **Allow changes**
when setting a password, and give a second password that lifts the limits.

## Taking things out

**Document → Export** writes pages as PNG or JPEG pictures, or the words of the file as plain
text. Neither is done for a protected file, as the result would not be protected.

**Extract pictures** saves the pictures shown on the pages. **Pictures to PDF** in the File menu
makes a new file with a page for each picture.

**Document details** shows the title, author, dates and other things the file says about itself.
**Remove details** takes them all out; save the file to keep that.

## Long work

Recognising text, comparing and doing something to many files show how far they are in the status
bar, with **Cancel**. Cancelled work changes nothing; a batch keeps the files already written.
After saving, extracting or a batch, **Open file** and **Show in folder** stand beside the message.

## Updates and problems

- On desktop, **Help**, **About Bear PDF** shows your version and processor architecture.
  **Signing details** shows the expected publisher, xTheBearx. **Copy fingerprint** copies the
  SHA-256 fingerprint of the certificate used to sign release checksums and Windows installers.
- **Help**, **Check for updates…** contacts GitHub only when you ask. **Release notes** opens
  that version in your browser. Copies installed without a setup or package can use that page
  for manual downloads.
- Before installing, Bear PDF checks the publisher's signature on the release checksums and compares
  the download with its checksum. If a check fails, the update stops. Check your connection and try
  again later. You can cancel until installation starts. Bear PDF asks about unsaved files before it
  closes. Your documents stay on your computer.
- **Open diagnostics folder** shows a short log of things that went wrong. It holds no file names or
  contents.

## All keys

On a Mac, use ⌘ where this list says Ctrl.

| Command | Key |
|---|---|
| Open | `Ctrl+O` |
| Save | `Ctrl+S` |
| Save a copy | `Ctrl+Shift+S` |
| Print | `Ctrl+P` |
| Close tab | `Ctrl+W` |
| Open closed tab again | `Ctrl+Shift+T` |
| Quit | `Ctrl+Q` |
| Undo | `Ctrl+Z` |
| Redo | `Ctrl+Y` |
| Copy | `Ctrl+C` |
| Find | `Ctrl+F` |
| Read | `Ctrl+1` |
| Edit | `Ctrl+2` |
| Pages | `Ctrl+3` |
| Forms | `Ctrl+4` |
| Sign | `Ctrl+5` |
| Redline | `Ctrl+6` |
| Zoom in | `Ctrl++` |
| Zoom out | `Ctrl+-` |
| Actual size | `Ctrl+0` |
| Next page | `Page Down` |
| Previous page | `Page Up` |
| First page | `Home` |
| Last page | `End` |
| Go to page | `Ctrl+G` |
| Full screen | `F11` |
| Rotate right | `Ctrl+R` |
| Rotate left | `Ctrl+Shift+R` |
| How to use Bear PDF | `F1` |
| Search commands | `Ctrl+K` |
| Keyboard shortcuts | `?` |
