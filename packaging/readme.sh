#!/usr/bin/env bash
# Stage desktop help offline and link other guides to this exact release.
set -euo pipefail
version=$1
destination=$2
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
source_dir=$(cd "$(dirname "$0")/.." && pwd)
base="https://github.com/xTheBearx/bear-pdf/blob/v$version"
mkdir -p "$destination/docs"
cp "$source_dir/docs/HELP.md" "$destination/docs/HELP.md"
sed -e "s|](docs/MOBILE.md|]($base/docs/MOBILE.md|g" \
    -e "s|](DEVELOPMENT.md)|]($base/DEVELOPMENT.md)|g" \
    "$source_dir/README.md" > "$destination/README.md"
