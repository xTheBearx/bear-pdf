# Developing Bear PDF

## Build and run

You need a current stable [Rust](https://rustup.rs).

```sh
cargo run --release -- file.pdf
```

On Linux the build also needs `libxkbcommon-dev` and `libwayland-dev` (or your system's
equivalents). The program uses the desktop's file dialogs (XDG portal) and `lp` (CUPS).

## Test

Tests run on your own computer, not on GitHub. Before committing, and before tagging:

```sh
bash tools/check.sh
```

The commands it runs are listed in [AGENTS.md](AGENTS.md).

## Mobile development

Start with the [mobile guide](docs/MOBILE.md). The
[Android host](mobile/android/README.md) and
[iOS and iPadOS host](mobile/ios/README.md) each have their own device
build and test instructions. Neither is part of the desktop tag workflow.

The operating system selects the app. Only the mobile hosts load
`mobile/web/index.html`. Local scripts and packaged fonts provide the
[Bear Design mobile controls](https://github.com/xTheBearx/bear-design/blob/main/MOBILE.md).
After safe insets, a usable height below 480 selects the header picker (B).
Otherwise a width below 600 selects bottom views (A). At 600 the rail (C)
appears, with a thumbnail pane at 840 when 480 remains for work. Keyboard
height is added back for this decision. Desktop controls ignore all
`touch-*` dimensions, including on touchscreens and in narrow windows.

The UI sends commands to a serial native worker. A host supplies a private
path for import, staging or recovery. JavaScript cannot supply the path or
acknowledge a save. The Rust service owns the document, validates edits and
inspects imports, including recovery copies. File bytes stay in the app.
Only the picker host transfers a copy to a chosen provider. See the
[code map](docs/CODE-MAP.md) for the entry points.

### Mobile checks

Run the usual desktop checks and the following in a full checkout. Use
Python 3.11.4 or later, a JDK with the Java compiler, and a Python virtual
environment. If Chromium is installed, set `BEAR_CHROMIUM` to its executable
and skip the browser installation.

```sh
python3 -m pip install playwright pillow reportlab pypdf
python3 -m playwright install chromium
rustup target add aarch64-linux-android aarch64-apple-ios
bash tools/check_mobile.sh
```

The script stages generated mobile assets, runs Rust and JVM tests, and
drives the production HTML through the host Rust library with temporary
picker paths. It exercises both message formats in Chromium. It also
compares 48 desktop scenes with the desktop after PR #22 at `458d1d7`.
A shallow checkout can pass `--reference /path/to/checkout` for a trusted
copy of that revision. The two ARM targets are checked when installed.
These tests do not exercise native system pickers or assistive technology.
Use the platform checklists on real devices before distribution.

The eight mobile reference frames use Chromium on Linux. For an intentional
visual change, run `python3 mobile/tests/test_visual.py --update` after the
mobile build, review the changed PNGs and repeat the checks. Keep desktop
references unchanged for mobile work.

## Publish a release

A release is the only thing that runs on GitHub.

1. Raise `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and merge to `main`.
2. Run `bash tools/check.sh`.
3. Tag the commit with the same version and push the tag:

```sh
git tag v0.1.0
```

```sh
git push origin v0.1.0
```

**Check for updates** in the program finds these files by their names and `SHA256SUMS`, so keep
both unchanged.

The workflow builds every package, checks that each installs on the system it is for, then
publishes the release with `SHA256SUMS`. If a step fails, nothing is published.

## Windows signing

A release stops unless the Windows files can be signed. Once, on your own Windows PC, run:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\new-signing-key.ps1
```

It makes a key and has you save it as the repository secrets `WINDOWS_CERTIFICATE` and
`WINDOWS_CERTIFICATE_PASSWORD`. The certificate is self-signed, so Windows still warns people
who download the setup program. Removing that warning needs a certificate bought from a
certificate authority.
