#!/usr/bin/env bash
# Download only the previous release fixtures pinned for this native runner.
set -euo pipefail
platform=$1
folder=$2
version=0.1.5
base=https://github.com/xTheBearx/bear-pdf/releases/download
mkdir -p "$folder"

fetch() {
  local name="bear-pdf-$version-$platform.$1"
  local file="$folder/$name" digest
  curl --fail --silent --show-error --location --proto '=https' --retry 3 \
    -o "$file" "$base/v$version/$name"
  digest=$(shasum -a 256 < "$file")
  if [[ ${digest%% *} != "$2" ]]; then
    echo "Unexpected SHA-256 for $name" >&2
    exit 1
  fi
}

case "$platform" in
  linux-x64)
    fetch deb \
      a39554055ee831f0ea755a9bb44f4ec674a5ccf7b389b87b459b41d89ec008dd
    fetch rpm \
      3b13979212c810e986e65429e98ba87894279241346f2e5821cb4724a703e73c
    fetch tar.gz \
      9dcf77b7f57152d44cbef581e160591221bdf0a8105b12d01a5978e53b0cfe9a
    ;;
  linux-arm64)
    fetch deb \
      a1ef133f55ee279941384f172c9d18c0147e47909b146e7f5b0adc891967db11
    fetch rpm \
      7d5c27921be676b0d732dfc2b8fbb6c0f80213b86e0211a53446c224c6f6efc5
    fetch tar.gz \
      389b9d10f80ce32101b290e7c3435bbc65ede3d086a29039df0fab16703d7530
    ;;
  macos)
    fetch dmg \
      0349c7c270f3646f1f63cdea5a254077dc9c6edc4d7a9cec4b5a0e93cbd3d7f0
    ;;
  *) exit 2 ;;
esac
echo "$version" > "$folder/version"
