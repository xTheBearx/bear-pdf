#!/usr/bin/env bash
# Installs Bear PDF for the current user and adds it to the applications menu.
# install.sh [PROGRAM]
set -eu
cd "$(dirname "$0")/.."
binary=${1:-target/release/bear-pdf}
test -x "$binary" || {
  echo "Build with cargo build --release --locked first" >&2
  exit 1
}
app="${HOME:?}/.local/bin/bear-pdf"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
apps="$data/applications"
case "$app" in
  *['"$`%\']*|*$'\n'*)
    echo 'Unsupported home directory character' >&2
    exit 1
    ;;
esac
# In the archive the icon is under assets; in the source it is under packaging.
icon=assets/bear-pdf.png
test -f "$icon" || icon=packaging/bear-pdf-256.png
install -Dm755 "$binary" "$app"
install -Dm644 "$icon" "$data/icons/hicolor/256x256/apps/bear-pdf.png"
mkdir -p "$apps"
cat > "$apps/bear-pdf.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Bear PDF
Comment=View and edit PDF files
Exec="$app" %F
Icon=bear-pdf
StartupWMClass=bear-pdf
Terminal=false
Categories=Office;Viewer;
MimeType=application/pdf;
DESKTOP
if command -v update-desktop-database >/dev/null; then
  update-desktop-database "$apps"
fi
echo "Installed $app. Your default PDF program was not changed."
