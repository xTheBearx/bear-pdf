# Working on Bear PDF

Bear PDF uses Rust for the desktop application and PDF engine. On phones
and tablets, the native hosts connect system pickers to an offline UI.
All platforms use `hayro` to draw pages and `lopdf` to edit them.
Start at [the code map](docs/CODE-MAP.md).

Behaviour that must be preserved:

- Every change is bytes in, bytes out (`edit::apply`), so undo can put the old file back.
- Saving replaces a file only once the new one is wholly written.
- Redaction removes what is under the black from the file; it never only covers it.
- Unsaved work is never dropped without asking.
- A protected file is never written without its password, recovery copies included.
- Signing only appends to the file, and a change that spoils a signature asks first.
- A batch never writes over a file.
- Files never leave the computer: text recognition runs in the program.
- No C or C++ PDF library.
- Every file from outside is tried by `guard::check` before the window reads it. What the window
  comes to read of a file, `inspect.rs` reads too.
- A file's scripts, actions and attachments are never run or opened. A link goes only to a page of
  the file, or to a web address that is shown and confirmed first (`links.rs`). Links are not
  clickable until the person turns that on in Settings.

## Standards

- [Bear coding standard](https://github.com/xTheBearx/bear-design/blob/main/CODING.md)
- [Bear code quality standard](https://github.com/xTheBearx/bear-design/blob/main/CODE_QUALITY.md)
- Before editing the window, the [Bear design guide](https://github.com/xTheBearx/bear-design/blob/main/DESIGN.md).
  Window colours and sizes come only from `assets/tokens.json`, read in `theme.rs`.

- On phones and tablets use the [mobile standard](https://github.com/xTheBearx/bear-design/blob/main/MOBILE.md).
  Keep desktop visuals unchanged. Only the native host can supply file paths
  and confirm a successful export. Run mobile inspection on the worker before
  opening files. Do not assume the desktop child process exists on mobile.

## Commands

Run tests locally. A GitHub workflow runs only for a tagged release: add no push or pull
request triggers.

Run from the repository root with a current stable Rust.

| Check | Command |
|---|---|
| Run | `cargo run --release -- file.pdf` |
| One test | `cargo test -p bear-pdf-core redaction` |
| Mobile and desktop appearance checks | `bash tools/check_mobile.sh` |
| Release readiness | `python3 tools/check_release.py v0.1.5` (use the intended tag) |
| Desktop and Rust checks | `bash tools/check.sh` |
| Windows build from Linux | `cargo build --release --target x86_64-pc-windows-gnu` (needs mingw-w64) |
| Code map | `python tools/code_map.py` |
| Source checks | `python ../bear-design/tools/check_standard.py . --parsers --native rust` |
