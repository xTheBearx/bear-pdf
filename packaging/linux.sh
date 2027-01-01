#!/usr/bin/env bash
# Builds a .deb, an .rpm and a .tar.gz for the binary's processor.
# linux.sh VERSION BINARY OUTPUT_FOLDER
set -euo pipefail
umask 022
version=$1 binary=$(realpath "$2") output=$(realpath "$3")
cd "$(dirname "$0")/.."
case "$(objdump -f "$binary")" in
  *x86-64*) arch=x64 deb=amd64 rpm=x86_64 ;;
  *aarch64*) arch=arm64 deb=arm64 rpm=aarch64 ;;
  *) echo "Unknown processor" >&2; exit 1 ;;
esac
name="bear-pdf-$version-linux-$arch"
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
root="$work/root" doc="$work/root/usr/share/doc/bear-pdf"
icons="$work/root/usr/share/icons/hicolor"

install -Dm755 "$binary" "$root/usr/bin/bear-pdf"
"${STRIP:-strip}" "$root/usr/bin/bear-pdf"
for size in 16 24 32 48 64 128 256 512; do
  install -Dm644 "packaging/bear-pdf-$size.png" \
    "$icons/${size}x$size/apps/bear-pdf.png"
done
install -Dm644 packaging/bear-pdf.svg "$icons/scalable/apps/bear-pdf.svg"
install -Dm644 packaging/bear-pdf.desktop \
  "$root/usr/share/applications/bear-pdf.desktop"
bash packaging/readme.sh "$version" "$doc"
sed -i 's|](assets/ocr/OCR-MODELS.md)|](OCR-MODELS.md)|g' "$doc/README.md"
install -Dm644 -t "$doc" LICENSE assets/ocr/OCR-MODELS.md \
  assets/fonts/{Inter-LICENSE,JetBrainsMono-OFL}.txt

# The newest C library features the program uses decide where it can run.
glibc=$(objdump -T "$binary" | grep -oP 'GLIBC_\K[0-9.]+' | sort -V | tail -1)
summary='PDF viewer and editor'

mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: bear-pdf
Version: $version
Architecture: $deb
Maintainer: Bear PDF <noreply@github.com>
Installed-Size: $(du -sk --exclude=DEBIAN "$root" | cut -f1)
Section: text
Priority: optional
Depends: ca-certificates, libc6 (>= $glibc), libgcc-s1, desktop-file-utils, libegl1, libgl1, \
libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, \
libx11-xcb1, libxcb1, libxcursor1, libxi6, libxkbcommon0, \
libxkbcommon-x11-0, libxrandr2
Recommends: xdg-desktop-portal, cups-client
Description: $summary
 Reads, marks up, edits, rearranges, fills in and redacts PDF files.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$root" "$output/$name.deb"
rm -r "${root:?}/DEBIAN"

# RPM finds the C library itself. The rest is loaded while running.
cat > "$work/bear-pdf.spec" <<SPEC
Name: bear-pdf
Version: $version
Release: 1
Summary: $summary
License: GPL-3.0-only
Requires: libEGL.so.1()(64bit), libGL.so.1()(64bit)
Requires: libwayland-client.so.0()(64bit), libwayland-cursor.so.0()(64bit), \
libwayland-egl.so.1()(64bit)
Requires: libX11.so.6()(64bit), libX11-xcb.so.1()(64bit), \
libxcb.so.1()(64bit), libXcursor.so.1()(64bit)
Requires: libXi.so.6()(64bit), libXrandr.so.2()(64bit)
Requires: libxkbcommon.so.0()(64bit), libxkbcommon-x11.so.0()(64bit), \
desktop-file-utils, ca-certificates
Recommends: xdg-desktop-portal, cups-client

%description
Reads, marks up, edits, rearranges, fills in and redacts PDF files.

%install
cp -a $root/. %{buildroot}/

%files
/usr/bin/bear-pdf
/usr/share/applications/bear-pdf.desktop
/usr/share/icons/hicolor/*/apps/bear-pdf.*
%doc /usr/share/doc/bear-pdf/README.md
%doc /usr/share/doc/bear-pdf/docs
%license /usr/share/doc/bear-pdf/LICENSE
%license /usr/share/doc/bear-pdf/Inter-LICENSE.txt
%license /usr/share/doc/bear-pdf/JetBrainsMono-OFL.txt
%license /usr/share/doc/bear-pdf/OCR-MODELS.md
%dir /usr/share/doc/bear-pdf
SPEC
rpmbuild --quiet -bb --target "$rpm" --define "_topdir $work/rpm" \
  --define '_build_id_links none' --define 'debug_package %{nil}' \
  --define '_binary_payload w19.zstdio' "$work/bear-pdf.spec"
cp "$work"/rpm/RPMS/$rpm/*.rpm "$output/$name.rpm"

mkdir -p "$work/$name/integration" "$work/$name/assets/fonts"
bash packaging/readme.sh "$version" "$work/$name"
cp LICENSE "$work/$name/"
cp packaging/bear-pdf-256.png "$work/$name/assets/bear-pdf.png"
cp assets/fonts/{Inter-LICENSE,JetBrainsMono-OFL}.txt "$work/$name/assets/fonts/"
mkdir -p "$work/$name/assets/ocr"
cp assets/ocr/OCR-MODELS.md "$work/$name/assets/ocr/"
cp integration/{install,uninstall}.sh "$work/$name/integration/"
cp "$root/usr/bin/bear-pdf" "$work/$name/"
tar -C "$work" -czf "$output/$name.tar.gz" "$name"
