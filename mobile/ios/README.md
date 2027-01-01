# Bear PDF on iPhone and iPad

This developer build targets physical arm64 devices running iOS or iPadOS
16.4 or later. It uses the bundled [mobile interface](../web/index.html)
and the [Rust mobile library](../../crates/bear-pdf-mobile). The Xcode
project uses the device library and cannot run in Simulator.

## Build and install

On a Mac with Xcode, the iOS SDK, XcodeGen, Python 3.11 or later and
stable Rust, run these commands from the Bear PDF repository root.

```sh
rustup target add aarch64-apple-ios
cd mobile/ios
bash prepare.sh
open BearPDF.xcodeproj
```

Select the BearPDF scheme, choose a signing team and connect a device in
Developer Mode. Set a unique bundle identifier if needed. Run the app
with **Product → Run**. Repeat `bash prepare.sh` after Rust, shared asset,
version or project configuration changes. This stages the fonts, colours
and icon, builds the Rust archive and regenerates the Xcode project.
The project expects the default Cargo target directory.

## Files and privacy

**Open PDF** uses Files to grant access to one document. The host reads
up to 32 MiB into a temporary copy, then releases access. The original
stays in place. **Save a copy** exports a new file with Files. Choose a
different name or location to keep both copies. Cancelling the picker
leaves edits unsaved. Each provider controls where it stores the copy,
including whether its contents sync to a cloud account.

The app uses one scene and one document session. Only the packaged
reader can send requests to the native host. The reader gets no file
paths or provider permissions. Temporary copies are removed when each
operation ends, with another cleanup on launch. The recovery folder
lives in Application Support and is excluded from backups.

## Verify on a device

Choose **Product → Test**. The tests check the bundled resources, reserved
commands, import limit, unique staging names and cleanup. Then try the
following steps on an iPhone and an iPad.

- Open a local PDF with networking off, rotate and enter Split View on
  iPad. Check that the page and selected tool stay put.
- Change Dynamic Type, turn on VoiceOver and show the keyboard. Make sure
  actions remain reachable and the keyboard alone does not switch views.
- Annotate a document. Cancel the export by swiping down and then save a
  copy. Open both files and verify that only the new one has the edit.
- Interrupt an edit by switching apps and returning. Check that a restart
  offers recovery after a completed unsaved edit.
- Try an unavailable provider and a PDF larger than 32 MiB. The current
  document should remain open after a failed import.
