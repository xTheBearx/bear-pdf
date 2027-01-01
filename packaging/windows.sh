#!/usr/bin/env bash
# Builds the Windows ZIP and installer. See sign.sh for optional signing.
# windows.sh VERSION BINARY x64|arm64 OUTPUT_FOLDER
# Needs nsis, openssl, osslsigncode and zip. Run on Linux, isolated from other
# code, because this script can see the signing key.
set -euo pipefail
version=$1 binary=$(realpath "$2") arch=$3 output=$(realpath "$4")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
name="bear-pdf-$version-windows-$arch"
mkdir -p "$work/$name/integration" "$work/$name/assets/fonts"
cp "$binary" "$work/$name/bear-pdf.exe"
bash packaging/sign.sh "$work/$name/bear-pdf.exe"
bash packaging/readme.sh "$version" "$work/$name"
cp LICENSE "$work/$name/"
cp assets/fonts/{Inter-LICENSE,JetBrainsMono-OFL}.txt "$work/$name/assets/fonts/"
mkdir -p "$work/$name/assets/ocr"
cp assets/ocr/OCR-MODELS.md "$work/$name/assets/ocr/"
cp integration/{install,uninstall}.ps1 "$work/$name/integration/"
rm -f "${output:?}/${name:?}.zip"
(cd "$work" && zip -qr "$output/$name.zip" "$name")

digest=$(sha256sum < "$work/$name/bear-pdf.exe" | cut -d " " -f1)
makensis -V2 -WX "-DVERSION=$version" "-DARCH=$arch" \
  "-DBINARY_SHA256=$digest" \
  "-DBINARY=$work/$name/bear-pdf.exe" \
  "-DSIGN=$PWD/packaging/sign.sh" "-DOUTPUT=$output/$name-setup.exe" \
  packaging/windows.nsi
bash packaging/sign.sh "$output/$name-setup.exe"
