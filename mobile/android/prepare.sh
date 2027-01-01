#!/usr/bin/env bash
# Build the ARM64 app library and copy the shared mobile assets for Gradle.
set -euo pipefail
cd "$(dirname "$0")/../.."
case "$(uname -s)" in
  Linux) host=linux-x86_64 ;;
  Darwin) host=darwin-x86_64 ;;
  *) echo "Run the Android preparation on Linux or macOS." >&2; exit 1 ;;
esac
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to the installed Android NDK}"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$host/bin"
linker="$bin/aarch64-linux-android30-clang"
if [[ ! -x "$linker" ]]; then
  echo "Could not find $linker" >&2
  exit 1
fi
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$linker"
python3 tools/mobile_assets.py
cargo rustc --locked --target aarch64-linux-android --release \
  --target-dir "$PWD/target" -p bear-pdf-mobile --lib --crate-type cdylib \
  -- -C link-arg=-Wl,-z,max-page-size=16384
