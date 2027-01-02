# Developing Bear PDF

## Build and run

You need a current stable [Rust](https://rustup.rs).

```sh
cargo run --release -- file.pdf
```

On Linux the build also needs `libxkbcommon-dev` and `libwayland-dev` (or your system's
equivalents). The program uses the desktop's file dialogs (XDG portal) and `lp` (CUPS).

## Test

Run the source tests locally with Rust, Bash and Python 3.11 or newer.
The desktop suite includes the release checks and their regression tests.
Run it before committing and before tagging.

```sh
bash tools/check.sh
```

The commands it runs are listed in [AGENTS.md](AGENTS.md).

### Desktop performance checks

Inspection and opening each build a page index for their own copy of the
document. Both use it to find annotations, fields and link destinations.
The index borrows the document and is discarded after reading. An edit,
undo or new file therefore cannot reuse stale page numbers. Keep the
separate inspection process in place when measuring startup.

The desktop cache targets 64 MiB of RGBA textures and 60 entries across
tabs. It first discards obsolete zoom levels and revisions, then the least
recently used pictures. Visible images and temporary previews stay pinned
even if they exceed the target. This budget excludes the document, render
buffers, graphics driver and other process memory. Above 2,359,296 pixels
per page, the canvas requests only visible tiles up to 1,024 by 768 pixels. Thumbnails stay separate from the tiles.

#### Pointer movement on long documents

The Pages sidebar builds controls for visible thumbnails and a small
margin. It reserves the same space and widget IDs for clipped pictures
and their numbers. Use the height of the rendered number at the current
display scale. A tiny per-row error can shift a thumbnail by many pixels
near the end of a long file. Keyboard input, focus, screen readers, menus
and held buttons keep the full list of controls available.

The canvas registers hover targets only for visible rows. It keeps the
active tab's page dimensions and widest row. A different tab, revision,
rotation or one-up/two-up mode replaces those measurements. Zoom changes
replace scaled sizes. Fitting to a new window or page still runs, using
the cached measurements.

Both views record the row tops and scroll extent during layout. Two
binary searches locate the visible rows and their neighbours. With a
stationary viewport, ordinary movement costs a lookup plus the visible
work. Scrolling changes the absolute origin, so the next pass measures
all rows again using egui's own rounding. Spacing, width, scale and
content changes also invalidate positions. During page jumps, text entry
and selection, the canvas supplies all sheet positions, including pages
outside the window. Each view keeps only one index.

#### Follow-up passes and presentation

The desktop opts into a local [eframe patch](vendor/eframe/src/native/present.rs).
The UI handles every input, updates the system cursor and processes worker
results. For passive motion the renderer compares drawing commands with
the last successful presentation. It skips clearing, drawing and swapping
only when the meshes, clipping, draw order, surface size, scale and
background agree. It retains one frame of geometry up to 4 MiB and never
copies window pixels.

egui 0.38 requests two follow-up passes per input batch. Always run the
first. The final empty pass can run logic alone when both preceding
frames matched and no other repaint was requested. egui's repaint
observer counts even coalesced requests, including delayed tooltips.
Keep the observer reserved for this check. An edit, focus change,
accessibility request or native damage requires the normal UI path.
A logic-only pass consumes the scheduled wake without resetting the
cursor. If another request arrives during that decision, wake the UI
again so a worker result never waits for another mouse move.

Changes to textures, button events, dragging, wheel input and changes to the
window require a fresh draw. Screenshots, multiple windows, custom paint
callbacks and external textures also bypass reuse. Keep direct OpenGL drawing
disabled while using this optimization. Run `cargo test --locked --test presentation`
to check the decision with synthetic frames.

On X11, the renderer waits until the end of the current input batch for
passive motion. This lets a simultaneous Expose event force a fresh draw.
Cover and uncover the window during a pointer sweep and verify that the
entire exposed area repaints.

The override uses [eframe 0.38.1](https://github.com/emilk/egui/tree/4c9460b644b27168d16fdadf646f4390aab2250f/crates/eframe)
under its [MIT license](vendor/eframe/LICENSE). Cargo uses the published
manifest, sources and icon. Bear Torrent shares the frame comparison.
The logic-only follow-up is specific to this checkout.
When updating, review the renderer pin in `tools/check_release.py` and the
motion tests. Remove the override and the app's opt-in when upstream can
skip identical frames and still repaint on native exposure.

Before tagging, compare locked release builds on the same display and
graphics backend. Record CPU time, wall time, frames presented and process
memory over at least three repetitions.

1. Hold a text selection beyond each scroll limit. After scrolling stops,
   the window should stop presenting frames. Reverse direction, select
   across a page boundary, release and check the selected text.
2. Open equivalent 250, 500, 1,000 and 2,000-page PDFs. Time the first
   visible page. Verify bookmarks, internal links, notes and form fields
   on early and late pages, including reordered pages.
3. At 200% zoom, advance 18 pages and go back. Compare peak memory, memory
   after resetting zoom and closing the tab, and reverse navigation speed.
   Zoom to 600%, rotate and pan across tile boundaries. Check for missing
   strips, misaligned text or stale images after changing tabs.
4. Over a plain part of a 250-page and a 2,000-page document, send 40
   pointer moves in two seconds. Allow 250 ms for the UI to settle. Count
   frames and compare CPU with the previous build. Unchanged paper should
   stay still. Check the cursor over a link, click, drag to select text,
   turn a page and scroll. Verify that exposing, resizing and restoring
   the window redraws it and that the next keyboard command works.
5. Repeat on 2,000 pages at 120 moves per second, then measure idle.
   Include 10,000 pages at the original rate where practical. Compare
   visits to rows and full UI passes separately from buffer swaps.
   Check a deep thumbnail click, its context menu, fit, zoom and selection
   with mixed page sizes and 125% scaling. Enable accessibility after a
   cached pass and check that the final page number remains available.
   The row, sidebar, canvas and presentation tests cover these paths
   without imposing a hardware-specific CPU threshold.

## Mobile development

Start with the [mobile guide](docs/MOBILE.md). The
[Android host](mobile/android/README.md) and
[iOS and iPadOS host](mobile/ios/README.md) each have their own device
build and test instructions. The [mobile release guide](docs/MOBILE-RELEASE.md)
covers the local signing workflow, physical devices and beta checks.
Mobile builds use separate source tags and independent build numbers.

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

Only the native host holds incoming URIs and URLs. It offers a one-use
identifier to the reader, which defers switching during edits, modal
operations and recovery. Both pickers and incoming files go through the
same private staging path. Android provider operations have a separate
120-second wait and a bounded pool. Late completion cannot mark a save.

The base page remains available behind a high-detail viewport. The
renderer clips the rotated page to a normalized rectangle. Each raster
is bounded by 2 million pixels and 2,048 per side, with a 16,384-unit
virtual dimension cap for regions. New requests cancel queued refinements
and invalidate superseded replies. An active Rust render runs to its
next checkpoint or completion. The web cache keeps only previously
visited neighbors within 12 MiB of estimated decoded and encoded storage.
This excludes browser overhead. Edits and memory warnings clear the cache.

### Mobile PDF safeguards

The Android service runs the Rust library in the private `:pdf` process.
The iOS 16.4 host runs one job on a serial queue in the app sandbox.
A 15-second watchdog covers each native job. Rust also checks a monotonic
12-second deadline between operations. Neither host repeats a command
after a timeout. The web bridge serialises thumbnail and foreground work,
drops old replies and waits for an explicit restart after worker loss.
A reconnect reads state before offering to render a page.

The 256 MiB budget counts live Rust allocations across worker threads.
Android can terminate its worker before a charge passes the limit.
The Apple host checks for 128 MiB of available memory before heavy work.
Rust checks estimated headroom and allocation peaks at safe points.
An individual native call can overrun those checks on Apple devices.
The budget excludes native UI, WebView and system memory. See the
[mobile guide](docs/MOBILE.md#privacy-and-limits) for user-facing limits.

Keep the following order for imports and recovery.

1. Check input size and visible PDF structure. Use strict `load_mobile`
   with a 16 MiB decoder ceiling for eager object and cross-reference
   streams. Recheck the resolved graph and page tree before rendering.
2. Build a checked display copy through `session/streams.rs`. Decode
   ordinary filters and supported scans into it before creating a Hayro
   source. Keep JPEG compressed after validating the dimensions. Pages,
   thumbnails, text and search all use this source. See the
   [decoder limits](#mobile-decoder-limits) below.
3. Check geometry and inspect annotations, forms, glyphs and sample
   renders. Keep at most 8 MiB of glyph records and strings per page.
   Revalidate edited bytes before replacing a revision. Requests and
   replies are limited to 256 KiB and 16 MiB respectively.
4. Before parsing a recovery copy, create and sync `recovery.attempt`.
   Clear it after the reader confirms a decoded full page, or when
   removing that draft. A thumbnail cannot confirm recovery. A blocked
   draft can be exported byte for byte through the picker. Its save
   acknowledgement never deletes the draft.

### Mobile decoder limits

Keep the original bytes for signature checks, history and export. Use
`edit::apply_mobile` to pair the current display source with the original
object tree. Rebuild a checked source on edits, undo, redo and recovery.
Never fall back to displaying the input if preparation fails. The
serialization buffer is capped at 96 MiB. Its contents are transient.

For ordinary streams allow at most four filters in decoding order.
Pair each with its own parameters. Permit an image codec only at the end
of an image stream. Cap each output at 16 MiB. Count intermediate bytes
and the larger of the final payload and original RGBA surface against
64 MiB per document. Count removed PNG row selectors too. This estimate
does not cover all parser or renderer allocations. Keep worker memory
checks and both deadlines active.

| Decoder | Additional checks |
|---|---|
| CCITT Group 3 and 4 | Strict row decoding into a fixed one-bit buffer. Check width, rows, alignment, polarity and the final row count. No damaged-row recovery. |
| JBIG2 | Strict embedded pages with a 16 MiB decoder limit. Cache up to eight global dictionaries at 4 MiB each. Count shared segments once. Allow 4,096 segments per stream, 16,384 per document and 65,536 symbols and patterns combined. |
| JPEG 2000 | Check boxed and raw codestream headers, dimensions, tile geometry, part ordering and component layout. Allow 1,024 tiles, 4,096 parts and one, three or four unsigned planes of uniform 1–16 bit precision. Request a 2,048-pixel target on the long edge. Check actual dimensions and scratch headroom before decoding to 8-bit display samples. |
| ASCIIHex, ASCII85, RunLength, Flate and LZW | Require complete streams and valid end markers or checksums. Support both LZW code-width conventions. Flate and LZW can use TIFF or PNG predictors. |
| Brotli | Bound streaming input and output steps to 32 KiB. Limit standard and extended headers to a 16 MiB history window. Check working memory separately. Allow TIFF and PNG predictors. Decline custom dictionaries and Brotli on eager object and cross-reference streams. |

Check inline images in page programs, including joined content streams,
forms, patterns and Type 3 glyphs. Accept packed masks and direct device
colours with unfiltered data or a single simple filter (ASCIIHex, ASCII85,
RunLength or Flate). Reject inline predictors, arrays and codecs that
would require replacing the drawing instructions to reuse checked data.
Treat unknown compression, external file streams and encrypted PDFs as
unsupported. All decoding stays local.

The small fixtures in `session/codec_samples.rs` exercise page and
thumbnail pixel colours, history, original compressed bytes and exported
copies. Use reduced test budgets for boundary cases. Run the focused
suite with `cargo test --locked -p bear-pdf-mobile --lib`.

### Mobile checks

Run the usual desktop checks and the following in a full checkout. Use
Python 3.11.4 or later, a JDK with the Java compiler, and a Python virtual
environment. If Chromium is installed, set `BEAR_CHROMIUM` to its executable
and skip the browser installation.

```sh
python3 -m pip install playwright pillow reportlab pypdf
python3 -m playwright install chromium
rustup target add aarch64-linux-android aarch64-apple-ios
cargo fetch --locked
bash tools/check_mobile.sh
```

Run packaging and checks sequentially. Both regenerate versioned assets.
The notice generator uses both locked mobile dependency trees offline.
The script stages these assets, runs Rust, JVM and Apple packaging tests, and
drives the production HTML through the host Rust library with temporary
picker paths. Use small injected budgets and clock values for boundary
tests. The suite exercises both host interfaces in Chromium, including
interruption, stale results, recovery confirmation and raw draft export. It also
compares 48 desktop scenes with the desktop after PR #22 at `458d1d7`.
The comparison sets the temporary reference desktop package to the
candidate version so both status bars show the same version. It still
checks all text, positions, colours and meshes. The candidate is unchanged.
A shallow checkout can pass `--reference /path/to/checkout` for a trusted
copy of that revision. The two ARM targets are checked when installed.
These tests do not exercise native system pickers or assistive technology.
Use the platform checklists on real devices before distribution.

The eight mobile reference frames use Chromium on Linux. For an intentional
visual change, run `python3 mobile/tests/test_visual.py --update` after the
mobile build, review the changed PNGs and repeat the checks. Keep desktop
references unchanged for mobile work.

## Publish a desktop release

The release workflow runs only for a stable `vX.Y.Z` tag. Mobile apps are
available to build from source and are outside this desktop workflow.

1. Update `workspace.package.version` in `Cargo.toml` and the local path
   dependency versions in the desktop, keys and mobile manifests. Refresh
   the four workspace entries in `Cargo.lock` with `cargo metadata --format-version=1`.
2. Update `integration/release-notes.md`. Keep the version and download
   placeholders. Check that the installation link opens the correct heading.
   The package scripts include offline desktop help and link other guides
   to the tagged revision.
3. Run both local suites. Check the proposed tag explicitly before pushing.
   For example, use the following commands for 0.1.6.

```sh
bash tools/check.sh
bash tools/check_mobile.sh
python3 tools/check_release.py v0.1.6
```

4. Merge to `main`, check that its tree matches the tested tree and tag
   that commit. Never move a published tag.

```sh
git tag v0.1.6
git push origin v0.1.6
```

The release builds 11 desktop packages. Both native Windows runners check
a real upgrade from the published 0.1.5 installer. They verify the prior
download against the pinned digest, install the new version over it,
check the new binary against the portable ZIP and verify that settings,
a recovery PDF and other PDF associations survive. The workflow also
checks fresh installation, reinstallation and removal. Update the two
fixture digests and version together when changing the upgrade baseline.

Keep package names and `SHA256SUMS` compatible with **Check for updates**.
The offline checker validates workspace versions, documentation links,
the package matrix and release note targets. To verify downloaded assets,
place only the 11 packages, `SHA256SUMS` and `SHA256SUMS.sig` in one directory.
Keep the rendered Markdown outside that directory. Both options are
independent.

```sh
python3 tools/check_release.py v0.1.6 --assets out --notes notes.md
```

### Signed update lists

The [manifest tool](packaging/manifest.sh) signs the exact bytes of
`SHA256SUMS` with RSA PKCS#1 v1.5 and SHA-256. Only the signing step
can use the PFX. The publish job validates all 11 downloads against the
list and checks its detached signature against the pinned public key.
Run `python3 tools/check_release.py --assets out` on Linux with OpenSSL and
the 13 downloaded files. The tag and filenames must match this checkout.

Older clients can still read the standard two-space checksum format.
New updaters require `SHA256SUMS.sig` and the exact ordered set of
application, version, platform and architecture names. Keep this list
stable. Stage changes with a compatible client before switching formats.
Previous clients cannot retroactively verify the new signature.

To rotate keys, first ship a transition version signed with the old key
that trusts the next key too. Keep encrypted offline backups separate
from the repository. If the old key is unavailable or compromised, use a
manual upgrade with a separately verified new fingerprint. Coordinate
all three apps, update the certificate, fingerprint tests, user notices
and environment secrets, then remove the retired key from later builds.
Regenerate the public updater key from the reviewed certificate with

```sh
openssl x509 -inform DER -in packaging/Bear-Windows.cer -pubkey -noout |
  openssl pkey -pubin -outform DER -out packaging/Bear-Update.der
```

See [Windows upgrade tests](docs/WINDOWS-UPGRADE.md) for the supported
upgrade path and the checks that run before publication.

## Windows signing

Windows releases after 0.1.5 use the same self-signed certificate
as Bear Torrent and Bear Player. The SHA-256 fingerprint of the
public DER certificate in `packaging/Bear-Windows.cer` is

```text
160C2F72951DE003913995F9FFCA72054886BE70D5067376BACDC0DE1D62304A
```

Both [0.1.5 installers](https://github.com/xTheBearx/bear-pdf/releases/tag/v0.1.5)
keep their original signature. Their certificate has this SHA-256 fingerprint.

```text
3636705208B8DDD005BD40BDA1678B9F446C93AE3FD8DEC275BB153E8070A81E
```

To inspect a single downloaded installer, use PowerShell 7 in its folder.
Compare the result with the fingerprint for that version. Windows may
still warn about a self-signed publisher.

```powershell
$file = (Get-Item .\bear-pdf-*-windows-*-setup.exe).FullName
$cert = (Get-AuthenticodeSignature -LiteralPath $file).SignerCertificate
$cert.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256)
```

### Provisioning the release environment

Use the original password-protected Bear Torrent PFX on a trusted
machine with PowerShell 7 and an authenticated GitHub CLI. The public
certificate alone cannot sign files. Restrict deployments to the
`release` environment to tags matching `v*`. From the checkout root,
run the helper and enter the PFX password at its prompt.

```powershell
.\packaging\set-signing-key.ps1 -Pfx 'C:\path\Bear.pfx'
```

The helper checks the certificate and the environment restrictions.
It sets `WINDOWS_CERTIFICATE` (Base64 PFX) and
`WINDOWS_CERTIFICATE_PASSWORD` in this repository's `release` environment.
Add `-All` to provision all three repositories together. Keep the PFX
and password out of source control, logs and command-line arguments.
After verifying the environment secrets, remove any older repository
secrets with these names. Coordinate key rotation across all three
projects, including their public certificates, fingerprints and tests.

Only the Windows packaging step receives these secrets. Releases set
`WIN_SIGN_REQUIRED=1`. The signer checks the PFX against the pinned
certificate, requests an RFC 3161 timestamp and verifies the signature
and signer before replacing each executable. This covers the portable
and installed app, setup and uninstaller on both x64 and ARM64. Missing
credentials or a failure stops the release. For unsigned local builds
leave both secrets and `WIN_SIGN_REQUIRED` unset.

Run `python3 -m unittest discover -s tools/tests` on Linux. Install
`openssl`, `osslsigncode`, `gcc-mingw-w64-x86-64`, `nsis` and `zip` for
the full signing tests. They create a disposable certificate and
executable, omit the network timestamp request and check that a wrong
certificate, incorrect password or damaged output leaves the original
file intact. Both packaging paths run with that same test executable.
Native release jobs still test the actual binaries on Windows.
