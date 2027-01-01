#!/bin/bash
# Build the device library, stage offline assets and generate the Xcode project.
set -euo pipefail
cd "$(dirname "$0")"/../..
python3 mobile/ios/package.py version
python3 tools/mobile_assets.py
export IPHONEOS_DEPLOYMENT_TARGET=16.4
cargo rustc --locked --target aarch64-apple-ios --release \
  -p bear-pdf-mobile --lib --crate-type staticlib --target-dir "$PWD/target"
cd mobile/ios
xcrun swift MakeIcon.swift
xcodegen generate
