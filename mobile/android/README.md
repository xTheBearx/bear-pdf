# Bear PDF for Android

The Android host packages the shared mobile interface with the Bear PDF Rust
engine for ARM64 phones and tablets running Android 11 (API 30) or later.
Use a current Android System WebView. The desktop application is separate.

## Build a debug APK

Use Linux x86-64 or macOS with Rust stable, Python 3.11 or newer, JDK 17 or
21, Gradle 8.14.3 and the Android SDK. Install SDK Platform 36, Build Tools
36.0.0, Platform Tools and NDK r27c or newer. Set `ANDROID_HOME` to the SDK
directory. These commands assume NDK r27c and a shell in the repository root.

```sh
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
rustup target add aarch64-linux-android
cargo fetch --locked
bash mobile/android/prepare.sh
gradle -p mobile/android assembleDebug
```

The preparation script builds the Rust library with 16 KiB page alignment.
It also prepares the mobile interface from the current tokens, fonts and
icon. Repeat preparation before packaging after changing those inputs or
the engine. Gradle packages the resulting shared library, the launcher
icon and the offline interface in `mobile/android/build/outputs/apk/debug/`.
Install the debug APK on a connected test device using Android Studio or
`adb install -r`. Use a separate signing setup for distribution.

## Build a signed candidate

Use the same application ID and signing identity for updates in each
channel. For Play, use the registered upload key and let Play sign the
installed APK. For direct downloads, use the long-lived APK signing key.
Run the appropriate task separately if those keys differ. Installations
signed by different keys cannot be upgraded in place.

Set the following environment variables through the build environment.
Keep keystores and passwords outside the checkout.

| Variable | Value |
|---|---|
| `BEAR_MOBILE_VERSION` | Numeric mobile version, for example `0.2.0` |
| `BEAR_MOBILE_BUILD` | Increasing version code, including each beta |
| `BEAR_ANDROID_KEYSTORE` | Absolute path to the signing keystore |
| `BEAR_ANDROID_KEY_ALIAS` | Signing key alias |
| `BEAR_ANDROID_STORE_PASSWORD` | Keystore password |
| `BEAR_ANDROID_KEY_PASSWORD` | Key password |

Reuse the same version when generating the offline assets. The release
build rejects a stale Help version, missing credentials or a missing
build number. A debug build can use the workspace version by default.

```sh
bash mobile/android/prepare.sh
gradle -p mobile/android --no-daemon bundleRelease
gradle -p mobile/android --no-daemon assembleRelease
```

Find the AAB and APK in `mobile/android/build/outputs` under
`bundle/release` and `apk/release`. Check the certificate fingerprints
against the expected keys before distributing either file. Use
`apksigner verify --verbose --print-certs` and `zipalign -c -P 16 -v 4`
on the signed APK. For the AAB run `jarsigner -verify` and
`bundletool dump config --bundle=path/to/app.aab` and confirm
`PAGE_ALIGNMENT_16K`. Test actual installed splits from the bundle on
a 16 KiB device as well as an ordinary 4 KiB device.

## Checks

Run `bash mobile/android/test.sh` from the repository root with a JDK. It
checks the command allowlist, copy names, interrupted writes, transfer
limits, stale replies, cleanup, deadlines and cancelling a stalled provider.
These JVM tests run without an Android SDK.

### Native instrumentation

On a dedicated ARM64 test device or profile, install the matching debug
and test APKs. Set `ANDROID_SERIAL` when multiple devices are connected.
Do not replace a user's installation to run this test. The test uses
temporary, pending Downloads entries and its own recovery directory.
It exercises the picker configuration, invalid shares, Binder, Rust,
page rendering, refusal to overwrite an original, failed exports, draft
retention and saving and reopening a rotated PDF.

```sh
bash mobile/android/prepare.sh
gradle -p mobile/android assembleDebug assembleDebugAndroidTest
adb install -r mobile/android/build/outputs/apk/debug/*-debug.apk
adb install -r -t mobile/android/build/outputs/apk/androidTest/debug/*-androidTest.apk
bash mobile/android/device-test.sh
```

### Physical-device checks

On a phone and a tablet, perform the following checks.

- Use **Open with** from Downloads and **Share** from an email attachment.
  Check a cold launch and a warm launch. Send a second PDF during a save,
  a pending recovery and an unsaved edit. Cancel the new file, keep the
  current document and verify that the original is unchanged.
- Try a cloud provider such as Google Drive or OneDrive. Repeat offline,
  revoke access and cancel the picker. Verify an inaccessible transfer
  cannot erase a draft. Check private cache cleanup after a forced stop.
- Change between System, Light and Dark. Confirm that system bars remain
  readable. Check that a low-memory notification frees optional previews
  while preserving the open page and edits.

- Choose **Open PDF** and cancel, then open a file through Android's picker.
  Verify that a file over 32 MiB is refused and the reader stays responsive.
- Switch views and rotate with a menu open. Resize in split screen, increase
  system text size to 200% and navigate with TalkBack. Check that bringing
  up the keyboard moves controls into reach without changing navigation.
- Use Back to dismiss a menu and check that unsaved work requires a choice.
  Cancel **Save a copy** and confirm the file still shows changes. Save,
  reopen the copy, then verify the original is intact.
- Press Back during a slow transfer, deny access or stall a provider
  until the timeout. Confirm edits stay available and the app remains
  responsive. A failed or cancelled save can leave a partial destination.
- With unsaved changes, leave the app and let the system stop its process.
  Reopen Bear PDF and verify that draft recovery is offered.
- In Android Studio, attach the debugger to `org.beardesign.pdf:pdf`.
  Stop only that process while opening a file. Verify the reader stays
  open and offers a restart. Repeat while the reader is idle.
- In a debug build, suspend only the PDF engine thread during a render.
  After 15 seconds the worker should stop. The main window must stay
  responsive. Verify that restarting does not retry the failed command.
- Interrupt a draft recovery before the page appears. Verify that the
  reader offers to save the original draft without parsing it again.

## Document handling

Only the bundled interface runs in the WebView. Android grants access to
one document at a time through the system picker, **Open with** or
**Share**. External documents require a readable `content` URI for one PDF.
The WebView receives only a one-use token for the most recent offer.
Opening a sent file follows the same size limits and Rust checks as the
picker. Resolve pending recovery and save or keep current work before
switching. The app requests no network or broad storage permission.
A selected provider can still sync its own files. Pick an on-device
folder to keep copies local.

The host stages each transfer in the app cache. On startup, the serial
transfer queue removes interrupted copies and IPC files before the next
reader request. The engine receives a private path. Only a successful
write and close of the new document mark the copy as saved. Recovery
files live in private app storage excluded from Android backup.
Clearing app data or uninstalling removes them.

## Worker process

The non-exported `PdfService` runs all Rust PDF work in the dedicated
`:pdf` process. A parser crash or an expired command ends that worker
while the reader stays in the main process. Both processes share the app
UID and access to its private storage. This contains crashes and hangs
but does not restrict the worker to a separate set of file permissions.

The interface sends a request identifier and a bounded private path over
Android Binder. A private exchange file carries up to 256 KiB of command
data and a second carries up to 16 MiB of reply data. Each exchange uses a
fresh identifier and removes its files on completion or failure.

Each engine call has a 15-second deadline. A separate clock in the worker
can terminate only its own process. The host also stops waiting at the
deadline, discards late results and asks the user to restart the reader.
An unsuccessful command is never replayed automatically.

The system picker waits for you. After selection, each provider transfer
has a two-minute time limit. Press Back during a slow transfer to stop
waiting. A late response cannot confirm a save. An operation already in
progress at the provider may still finish. Check the destination before
trying again. If two providers are still stalled, Bear PDF refuses further
transfers until one finishes to keep memory use bounded.
