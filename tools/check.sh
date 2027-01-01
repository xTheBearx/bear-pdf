#!/usr/bin/env bash
# Runs every check of the source on this computer.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 tools/check_release.py
python3 -m unittest discover -s tools/tests
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
# The other systems' code is checked too, where their targets are installed.
for target in x86_64-pc-windows-gnu aarch64-apple-darwin; do
  if rustup target list --installed | grep -qx "$target"; then
    cargo clippy --locked --target "$target" -- -D warnings
  else
    echo "Skipped $target: add it with rustup target add $target"
  fi
done
cargo test --locked
python3 tools/code_map.py --check
if test -f ../bear-design/tools/check_standard.py; then
  python3 ../bear-design/tools/check_standard.py . --parsers --native rust --fail-on required |
    tail -1
else
  echo "Skipped the design checker: ../bear-design is not here"
fi
