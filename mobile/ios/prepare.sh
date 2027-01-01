#!/bin/bash
# Build the device library, stage offline assets and generate the Xcode project.
set -eu
cd "$(dirname "$0")"/../..
python3 tools/mobile_assets.py
export IPHONEOS_DEPLOYMENT_TARGET=16.4
cargo rustc --locked --target aarch64-apple-ios --release \
  -p bear-pdf-mobile --lib --crate-type staticlib --target-dir "$PWD/target"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
test -n "$version"
cd mobile/ios
printf 'MARKETING_VERSION = %s\n' "$version" > Version.xcconfig
xcrun swift MakeIcon.swift
xcodegen generate
