# Releasing Bear PDF on phones and tablets

The mobile preview is distributed as source. This checklist describes the
first mobile trial. A local build or a passing report does not establish
that a trial has taken place.

## 1. Prepare an internal build

Use a clean, full checkout of a reviewed commit. Keep signing credentials,
test records and outputs outside it. Run `cargo fetch --locked`, then
`bash tools/check.sh` and `bash tools/check_mobile.sh` sequentially. Check
the Android JVM tests, Apple package checks, Rust tests, touch and keyboard
tests, eight mobile images and 48 desktop comparisons. The desktop
`vX.Y.Z` workflow stays independent.

The mobile workflow runs on a local signing machine. The release manager
tags the reviewed source separately for mobile. The tool checks the exact
tag, version and clean checkout. It never creates tags, uploads a binary,
invites testers or publishes a store listing.

| Stage | Example source tag | Evidence needed to build |
|---|---|---|
| Internal alpha | `mobile-v0.2.0-alpha.1` | Local checks and signing setup |
| Limited external beta | `mobile-v0.2.0-beta.1` | Alpha results and distribution review |
| Release candidate | `mobile-v0.2.0-rc.1` | Beta results over at least 14 days |
| Stable | `mobile-v0.2.0` | Candidate results on the exact stable commit |

Use increasing numeric builds per channel, including replacement builds.
The example numbers are illustrative. Record the highest uploaded number
from each console before choosing the next. Use the same numeric version
in each phase. Keep the desktop workspace version unchanged.

### Signing and packaging

- Follow the [Android build guide](../mobile/android/README.md). Keep a
  backup of the long-lived signing identity. Configure Play App Signing
  with a separate upload key where appropriate. Use the correct key and
  expected certificate for each channel. Set `BEAR_ANDROID_CERT_SHA256`
  from a trusted certificate record. Put Android Build Tools 36.0.0 on
  PATH and set `BUNDLETOOL_JAR` to a local bundletool all-in-one JAR.
- For the [Apple build](../mobile/ios/README.md), register the bundle ID,
  set the signing team, install its identity and profiles, and supply
  `BEAR_APPLE_EXPORT_OPTIONS` for an offline App Store Connect export.
  Use a Mac with Xcode 26 or newer. Validate the archive in Organizer.
- Choose one channel per invocation. Use an existing private output folder.
  These commands assume the example tag is already checked out.

```sh
python3 tools/mobile_release.py play mobile-v0.2.0-alpha.1 2001 "$OUT"
python3 tools/mobile_release.py apk mobile-v0.2.0-alpha.1 2001 "$OUT"
python3 tools/mobile_release.py apple mobile-v0.2.0-alpha.1 2001 "$OUT"
```

The command prepares assets and builds the selected package. Android checks
the manifest, signing certificate, bundled files, ABI, ELF segments and
16 KiB alignment. Apple checks signing, team, device family, SDK, build,
privacy manifest and the packaged reader. Keep each package, its SHA-256
file, exact source and symbol files. Do not distribute a developer build.

## 2. Review rights, privacy and store materials

Before sending anything to testers outside the development team, record
who reviewed these items and where the decision is kept.

- Have qualified counsel review the [GPL-3.0-only license](../LICENSE),
  contributor and dependency rights, font terms and the chosen distribution
  agreements, especially Apple's usage rules. If rights are unclear, hold
  that channel. Include corresponding source, build instructions and
  required notices alongside distribution.
- Review the notice inventory in Help. The generator uses both locked
  mobile runtime graphs. Check its supplemental texts for alloc-stdlib
  and the crates using a shared Apache license whenever dependencies change.
- Verify the [privacy policy](MOBILE-PRIVACY.md) against the actual build.
  Check its public URL without authentication and put it in both listings.
  Use a stable public web page if the store cannot accept the repository
  URL. Supply a support contact and check the in-app policy offline.
- Complete Google Play Data safety and Apple App Privacy for that build.
  Review local PDF processing, provider-selected sync, diagnostics, no
  app analytics, no tracking and no account. Inspect Apple's generated
  privacy report and required API reasons. Reassess any new SDK.
- Supply accurate age and content ratings, export answers, descriptions,
  screen captures of both form factors with synthetic PDFs, accessibility
  details and review notes. State single-document limits and read-only
  signatures. Never use a customer PDF for screenshots or diagnostics.

See the [Play user data policy](https://support.google.com/googleplay/android-developer/answer/10144311),
[App Review guidelines](https://developer.apple.com/app-store/review/guidelines/)
and [Apple agreements](https://developer.apple.com/support/terms/).

## 3. Test on physical devices

Use dedicated test devices. Keep native test output private and use
synthetic documents. On Android run `bash mobile/android/device-test.sh`
after installing the matching debug and instrumentation APKs. On Apple
run `bash mobile/ios/test-device.sh` for each selected device. Repeat the
manual checks with the signed channel build, including an actual
Play-delivered split install for Play.

| Class | Coverage |
|---|---|
| Low-memory Android phone | ARM64, Android 11 where available, pressure and restarts |
| Current Android phone | Target SDK behavior, shares, Back and insets |
| Android tablet | Multi-window, resizing, keyboard and stylus |
| Older iPhone | iOS 16.4 where available, backgrounding and low memory |
| Current iPhone | Files, VoiceOver and interruptions |
| iPad | Split View, keyboard, Apple Pencil and large text |

For every class complete the platform guide and the following checks.

1. Install, apply edits, upgrade in place and recover the draft. Make sure
   it survives interruption and does not reopen in a crash loop.
2. Open from mail and Files or Downloads with and without a session.
   Try switching while a text entry, save or recovery decision is open.
3. Repeat with local storage, Google Drive, OneDrive and iCloud where
   offered. Test offline, cancelled, revoked, low-storage and stalled
   transfers. Check an incomplete destination separately.
4. Save and reopen annotations, forms and reordered pages. Compare the
   original byte for byte. Check protected and signed document behavior.
5. Pan at high zoom on a large scan and read small type. Rotate the screen,
   change theme and use split screen. Run an extended reading and editing
   session with repeated page changes, sleep and application switching.
6. Use the screen reader, 200% text and largest supported text sizes.
   Check focus, keyboard shortcuts, pinch, tap and stylus alternatives.
7. On Android include both 4 and 16 KiB environments across devices.
   Record actual page sizes with `adb shell getconf PAGE_SIZE`.

Create a blank record per platform, for the tag actually tested.

```sh
python3 tools/mobile_trial.py android mobile-v0.2.0-alpha.1 \
  "$(git rev-parse HEAD)" 2001 "$OUT/android-alpha.json"
```

Use `ios` for the Apple record. Record a reviewer, model, OS and private
evidence reference per device. Enter true only for passed checks and
completed reviews. Supply actual unresolved counts and, on Android, the
verified `page_sizes_kib` list. A blank cell blocks promotion. A record
is a human attestation. The tool checks consistency, not authenticity.

## 4. Run a limited beta

Start Android in Play internal testing, then run a closed test. Send
iPhone and iPad builds through TestFlight and complete any beta review.
An example after checking out the beta tag follows.

```sh
python3 tools/mobile_release.py play mobile-v0.2.0-beta.1 2002 "$OUT" \
  --evidence "$OUT/android-alpha.json"
```

Collect reports with the build, OS, device class, operation, expected and
actual result, and steps using a synthetic file. Never request private PDFs.
Review feedback daily. Pause distribution for data loss, freezes or a
reproducible crash. Reproduce, fix and add a regression before resuming.

Record the trial start and end in ISO dates and a feedback review reference.
Allow at least 14 full days. Check [Play account eligibility](https://support.google.com/googleplay/android-developer/answer/14151465)
and record whether its closed-test requirement applies. When it does,
record the number of testers continuously opted in throughout that period.
At least 12 are needed. Confirm production access separately in Play Console.

For the candidate, pass the completed beta record. For stable, carry the
beta summary into the candidate record and rerun the device checks. Reject
any open data loss, crashes, hangs or release blockers. Stable must point
at the tested candidate commit. Verify the final package on devices before
submission. Use a staged rollout where available. Monitor each channel
and halt further distribution if a blocking issue appears.
