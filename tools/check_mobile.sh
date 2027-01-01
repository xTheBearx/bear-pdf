#!/usr/bin/env bash
# Exercise Rust, Android transfers, mobile interactions and desktop rendering.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 tools/mobile_assets.py
cargo test --locked -p bear-pdf-mobile --lib
cargo rustc --locked -p bear-pdf-mobile --lib --crate-type cdylib
bash mobile/android/test.sh
python3 -m unittest discover -s mobile/ios/checks -v
python3 -m unittest discover -s mobile/tests -v
python3 integration/desktop_appearance.py "$@"
for target in aarch64-linux-android aarch64-apple-ios; do
  if rustup target list --installed | grep -qx "$target"; then
    cargo clippy --locked -p bear-pdf-mobile --target "$target" -- -D warnings
  else
    echo "Skipped $target. Install the target with rustup target add $target."
  fi
done
