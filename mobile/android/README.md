# Bear PDF for Android

The Android host packages the shared mobile interface with the Bear PDF Rust
engine for ARM64 phones and tablets running Android 11 (API 30) or later.
Use a current Android System WebView. The desktop application is separate.

## Build a debug APK

Use Linux x86-64 or macOS with Rust stable, Python 3.11 or newer, JDK 17 or
21, Gradle 8.10.2 and the Android SDK. Install SDK Platform 35, Build Tools
35.0.0, Platform Tools and NDK r27c or newer. Set `ANDROID_HOME` to the SDK
directory. These commands assume NDK r27c and a shell in the repository root.

```sh
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
rustup target add aarch64-linux-android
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

## Checks

Run `bash mobile/android/test.sh` from the repository root with a JDK. It
checks the command allowlist, copy names, interrupted writes, transfer
limits, stale replies, disconnects and worker deadlines. The JVM tests
exercise the coordination code without an Android SDK. Device tests are
also needed to check Android's service lifecycle and process termination.

On a phone and a tablet, perform the following checks.

- Choose **Open PDF** and cancel, then open a file through Android's picker.
  Verify that a file over 32 MiB is refused and the reader stays responsive.
- Switch views and rotate with a menu open. Resize in split screen, increase
  system text size to 200% and navigate with TalkBack. Check that bringing
  up the keyboard moves controls into reach without changing navigation.
- Use Back to dismiss a menu and check that unsaved work requires a choice.
  Cancel **Save a copy** and confirm the file still shows changes. Save,
  reopen the copy, then verify the original is intact.
- Interrupt a save or deny access. Confirm an error leaves the edits
  available. A provider may leave a partial destination if writing fails.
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
one document at a time through the system picker. The app requests no
network or broad storage permission. A selected provider can still sync its
own files. Pick an on-device folder to keep copies local.

The host stages each transfer in the app cache. The engine receives a
private path. Only a successful write and close of the new document mark
the copy as saved. Recovery files live in private app storage excluded
from Android backup. Clearing app data or uninstalling removes them.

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
An unsuccessful command is never replayed automatically. A system picker
or storage provider can take longer than the engine deadline.
