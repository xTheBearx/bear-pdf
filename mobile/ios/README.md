# Bear PDF on iPhone and iPad

This preview targets physical ARM64 devices running iOS or iPadOS 16.4
or later. The native host connects Files and a [bundled reader](../web)
to the [Rust library](../../crates/bear-pdf-mobile). It links an iPhoneOS
archive. A simulator needs a different build of the library.

## Build and install

On a Mac with Xcode 26 or later, XcodeGen, Python 3.11 or later and stable
Rust, run these commands from the repository root.

```sh
rustup target add aarch64-apple-ios
cargo fetch --locked
cd mobile/ios
bash prepare.sh
open BearPDF.xcodeproj
```

Choose the BearPDF scheme, select a development team and connect a test
device in Developer Mode. Choose **Product → Run**. Repeat preparation
after changing Rust, shared assets, version or project settings. The
script builds the Rust archive under the repository's `target` directory
and generates the offline assets, app icon and Xcode project.

## Open and save

Select a PDF in **Files** and choose Bear PDF, or use **Open PDF** inside
the reader. Installed file providers such as iCloud Drive, Google Drive
and OneDrive can appear in Files. To work offline, download a local copy
first. Provider availability and cloud synchronization depend on the
provider and account.

One scene handles one document. Cold launch and a new file sent to a
running reader use the same import path. UIKit retains only the newest
pending URL in memory. WebKit receives a single-use identifier and can
request or decline that offer. Complete any pending recovery or save a
copy of your edits before switching. The current PDF stays open if the
new import fails validation.

The app registers as a PDF viewer. Even when iOS grants access in place,
the worker reads a temporary copy and leaves the original untouched.
The worker coordinates reads through Files, checks the 32 MiB size limit
during the copy and rejects empty or incomplete downloads. It releases
scoped access after copying. Legacy handoffs can also supply a copy in
the app's Documents/Inbox folder.

**Save a copy** exports through Files. Choose a distinct name or location.
The app keeps unsaved changes until Files confirms the export. Cancelling
or losing a provider connection can leave an incomplete destination file.
Check the copy before discarding edits.

## Interruptions and resource limits

Only the bundled main frame can send requests to the host. The serial
worker accepts one operation at a time. WebKit messages are limited to
256 KiB and replies to 16 MiB. The worker checks for at least 128 MiB of
[available app memory](https://developer.apple.com/documentation/os/os_proc_available_memory)
before expensive work. This is an estimate. Saving, closing and confirming
a recovered page stay available under pressure. A memory warning asks the
reader to release cached previews and zoom detail. The Rust engine also
checks allocation and elapsed time at cooperative checkpoints.

After 15 seconds, the host reports a timeout and ignores late results.
Time in the system picker does not count. The watchdog can ask Files
to cancel a pending read. Active native work can still finish. Wait for
the worker to return, reconnect manually and check the document before
repeating an edit. If iOS reclaims WebKit, the app reloads the interface
and asks before showing a page again.

The native worker shares the app process. An unrecoverable native error
or iOS termination can close the whole app. When an edit is in flight the
app requests brief background time to finish writing the draft. The OS
can deny or end this time. Only edits written to recovery can survive a
restart. The private recovery directory is excluded from backups.
Staged transfers are removed on completion and cleaned again on launch.
The app covers the reader when entering the background.

## Tests

Run the portable package checks on any development host from `mobile/ios`.

```sh
python3 -m unittest discover -s checks -v
```

Use a dedicated test device with local development signing configured.
Run **Product → Test** or supply the development team and device ID.

```sh
export BEAR_APPLE_TEAM_ID=YOURTEAMID
export BEAR_IOS_UDID=YOUR_DEVICE_ID
bash test-device.sh
```

The script writes a fresh `.xcresult` under `build`. Keep this private.
Test results can include screenshots or device details. XCTest covers
the native request boundary, replacement offers, incomplete transfers,
timeouts, memory checks and startup after WebKit termination. UI tests
exercise Help on the real WebKit view across rotation, large text and a
return from the Home Screen.

On an older supported iPhone, a current iPhone and an iPad, also record
the exact build, device, OS, outcome and unresolved problems for each
manual check.

- Start from Files, open a second PDF while editing and choose to stay.
  Repeat while a draft awaits recovery. Verify that a stale offer cannot
  open the wrong file.
- Try local and cloud providers offline, revoke access during a read and
  try an oversized PDF. The existing document must remain available.
- Annotate a file, fill a form and rotate a page. Leave Files open for
  over 15 seconds, cancel the export, then retry and reopen both files.
  Confirm only the copy has the changes.
- Interrupt an edit by switching apps and locking the device. Relaunch
  after an applied edit, recover it and verify a signed test upgrade
  preserves the draft. Check recovery failure and export without parsing.
- Check a detailed scan at high zoom, low memory, portrait, landscape and
  iPad multitasking. Verify reading position, active view and edits.
- Try both themes, the largest Dynamic Type sizes, VoiceOver, an external
  keyboard and Apple Pencil where supported. The VoiceOver escape gesture
  should dismiss the keyboard or active sheet before leaving the document.

## Archive and TestFlight preparation

Use the registered bundle ID `io.github.xthebearx.bear-pdf.mobile` and a
team with local signing assets. Select a new positive build number for
each upload. The following example only prepares a signed archive.

```sh
export BEAR_MOBILE_VERSION=0.2.0
export BEAR_MOBILE_BUILD=1052
export BEAR_APPLE_TEAM_ID=YOURTEAMID
bash archive.sh
```

For manual signing, also set `BEAR_APPLE_PROFILE` to the name of the
installed distribution profile. For local IPA export, set
`BEAR_APPLE_EXPORT_OPTIONS` to an absolute path to a private Apple export
plist before running the script. Use method `app-store-connect`,
destination `export` and Boolean `manageAppVersionAndBuildNumber` set to
false. Store signing material outside the repository.

The script checks the signed archive in `build/BearPDF.xcarchive` and,
if requested, the exported `build/export/BearPDF.ipa`. It verifies team,
identity, version, SDK, device family, privacy manifest and offline assets.
Move previous output aside before the next build. The script neither
uploads builds nor starts a beta.

Before TestFlight, validate the archive in Organizer and generate its
privacy report. Compare the final linked app and dependencies with
[Apple's required reason API guidance](https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api)
and [reason codes](https://developer.apple.com/documentation/bundleresources/app-privacy-configuration/nsprivacyaccessedapitypes/nsprivacyaccessedapitypereasons).
The manifest declares local file metadata for app storage (`C617.1`)
and user-granted files (`3B52.1`), and elapsed-time calculations for the
worker deadlines (`35F9.1`). It declares no tracking or collection.
Reconcile the report with the App Store privacy answers, support page and
license review before external testing. Test an upgrade through TestFlight
and keep that evidence separate from locally signed development runs.
