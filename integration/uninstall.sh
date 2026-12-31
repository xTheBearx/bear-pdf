#!/usr/bin/env bash
# Removes what install.sh added. Settings and recovery copies are kept.
set -eu
data="${XDG_DATA_HOME:-${HOME:?}/.local/share}"
apps="${data:?}/applications"
rm -f "${HOME:?}/.local/bin/bear-pdf" "${apps:?}/bear-pdf.desktop" \
  "${data:?}/icons/hicolor/256x256/apps/bear-pdf.png"
if command -v update-desktop-database >/dev/null && test -d "$apps"; then
  update-desktop-database "$apps"
fi
echo "Bear PDF removed. Settings and recovery copies were kept."
