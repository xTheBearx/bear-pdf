#!/usr/bin/env bash
# Builds a disk image for Intel and Apple Macs.
# macos.sh VERSION X64_BINARY ARM64_BINARY OUTPUT_FOLDER
# Runs on macOS only.
set -euo pipefail
umask 022
version=$1 x64=$2 arm64=$3 output=$(cd "$4" && pwd)
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
app="$work/image/Bear PDF.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
lipo -create "$x64" "$arm64" -output "$app/MacOS/bear-pdf"
strip -x "$app/MacOS/bear-pdf"
cd "$(dirname "$0")/.."
cp packaging/bear-pdf.icns "$app/Resources/"
cp LICENSE assets/ocr/OCR-MODELS.md "$app/Resources/"
cp assets/fonts/{Inter-LICENSE,JetBrainsMono-OFL}.txt "$app/Resources/"
sed "s/@VERSION@/$version/" packaging/Info.plist > "$app/Info.plist"
plutil -lint "$app/Info.plist"
# Use "-" for ad hoc signing without an Apple developer account.
codesign --force --sign - "$work/image/Bear PDF.app"
codesign --verify --strict "$work/image/Bear PDF.app"
ln -s /Applications "$work/image/Applications"
hdiutil create -quiet -fs HFS+ -format UDZO -volname "Bear PDF" \
  -srcfolder "$work/image" "$output/bear-pdf-$version-macos.dmg"
