Bear PDF @VERSION@ views and edits PDF files on Linux, Windows and macOS.

## What’s new

- The Windows installer checks the replacement before switching versions.
  Close Bear PDF first and save open documents. Settings are kept.
- Windows builds now use the same self-signed certificate as Bear Torrent.
  Windows may still warn that it cannot verify the publisher. Compare the
  [fingerprint](https://github.com/xTheBearx/bear-pdf/blob/v@VERSION@/DEVELOPMENT.md#windows-signing)
  if you are unsure. PDF document signing is unchanged.
- **Help** shows the version, architecture, publisher and release notes.
  When installing future updates, Bear PDF checks the signature on the
  download list as well as the downloaded file. You can cancel before
  installation begins.
- The [phone and tablet preview](https://github.com/xTheBearx/bear-pdf/blob/v@VERSION@/docs/MOBILE.md)
  is available from source. This release includes desktop downloads only.

## Choose your download

| System | Intel or AMD 64-bit | ARM64 |
|---|---|---|
| Windows 10 or 11 | [Setup (x64)][win-x64] | [Setup (ARM64)][win-arm64] |
| Windows portable | [ZIP (x64)][zip-x64] | [ZIP (ARM64)][zip-arm64] |
| Ubuntu 22.04+, Debian 12+, Mint 21+ | [DEB (x64)][deb-x64] | [DEB (ARM64)][deb-arm64] |
| Fedora | [RPM (x64)][rpm-x64] | [RPM (ARM64)][rpm-arm64] |
| Other Linux with glibc 2.35+ | [Archive (x64)][linux-x64] | [Archive (ARM64)][linux-arm64] |
| macOS 11+ | [Universal DMG][mac] | [Universal DMG][mac] |

On macOS, open the disk image and drag Bear PDF to Applications. The app is not notarised by Apple. If macOS blocks it, you can allow it under **System Settings → Privacy & Security → Open Anyway**.

On Linux, open the DEB or RPM in your package manager. For an archive, extract it and run `bash integration/install.sh bear-pdf` inside the extracted folder.

[Installing](https://github.com/xTheBearx/bear-pdf/blob/v@VERSION@/README.md#install-on-desktop) · [SHA-256 checksums][checksums] · [Signature][signature]

[win-x64]: @DOWNLOAD@/bear-pdf-@VERSION@-windows-x64-setup.exe
[win-arm64]: @DOWNLOAD@/bear-pdf-@VERSION@-windows-arm64-setup.exe
[zip-x64]: @DOWNLOAD@/bear-pdf-@VERSION@-windows-x64.zip
[zip-arm64]: @DOWNLOAD@/bear-pdf-@VERSION@-windows-arm64.zip
[deb-x64]: @DOWNLOAD@/bear-pdf-@VERSION@-linux-x64.deb
[deb-arm64]: @DOWNLOAD@/bear-pdf-@VERSION@-linux-arm64.deb
[rpm-x64]: @DOWNLOAD@/bear-pdf-@VERSION@-linux-x64.rpm
[rpm-arm64]: @DOWNLOAD@/bear-pdf-@VERSION@-linux-arm64.rpm
[linux-x64]: @DOWNLOAD@/bear-pdf-@VERSION@-linux-x64.tar.gz
[linux-arm64]: @DOWNLOAD@/bear-pdf-@VERSION@-linux-arm64.tar.gz
[mac]: @DOWNLOAD@/bear-pdf-@VERSION@-macos.dmg
[checksums]: @DOWNLOAD@/SHA256SUMS
[signature]: @DOWNLOAD@/SHA256SUMS.sig
