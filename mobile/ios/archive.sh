#!/bin/bash
# Archive for Organizer, optionally export an IPA, and never upload from here.
set -euo pipefail
cd "$(dirname "$0")"
: "${BEAR_APPLE_TEAM_ID:?Set BEAR_APPLE_TEAM_ID to your signing team}"
: "${BEAR_MOBILE_VERSION:?Set BEAR_MOBILE_VERSION to the release version}"
: "${BEAR_MOBILE_BUILD:?Set BEAR_MOBILE_BUILD to a new positive build number}"

archive="$PWD/build/BearPDF.xcarchive"
output="$PWD/build/export"
options="${BEAR_APPLE_EXPORT_OPTIONS:-}"
for path in "$archive" "$output"; do
    if [[ -e "$path" || -L "$path" ]]; then
        echo "Move $path to a safe location before building again." >&2
        exit 1
    fi
done
if [[ ! "$BEAR_APPLE_TEAM_ID" =~ ^[A-Z0-9]{10}$ ]]; then
    echo 'BEAR_APPLE_TEAM_ID must contain ten letters or digits.' >&2
    exit 1
fi
if [[ -n "$options" ]]; then
    python3 package.py options "$options"
fi
if ! command -v xcodebuild >/dev/null || ! command -v xcodegen >/dev/null; then
    echo 'Use a Mac with Xcode 26 or later and XcodeGen installed.' >&2
    exit 1
fi
version=$(xcodebuild -version | awk '/^Xcode / {print $2}')
sdk=$(xcrun --sdk iphoneos --show-sdk-version)
if [[ "${version%%.*}" -lt 26 || "${sdk%%.*}" -lt 26 ]]; then
    echo 'Select Xcode 26 or later with an iOS 26 or newer SDK.' >&2
    exit 1
fi

verify_app() {
    local app="$1"
    codesign --verify --strict "$app"
    codesign --display --verbose=4 "$app" 2>&1 |
        grep -Fx "TeamIdentifier=$BEAR_APPLE_TEAM_ID"
    python3 package.py verify "$app"
}

bash prepare.sh
signing=(CODE_SIGN_STYLE=Automatic)
if [[ -n "${BEAR_APPLE_PROFILE:-}" ]]; then
    signing=(CODE_SIGN_STYLE=Manual 'CODE_SIGN_IDENTITY=Apple Distribution'
        "PROVISIONING_PROFILE_SPECIFIER=$BEAR_APPLE_PROFILE")
fi
mkdir -p build
xcodebuild archive -project BearPDF.xcodeproj -scheme BearPDF \
    -configuration Release -destination 'generic/platform=iOS' \
    -archivePath "$archive" "DEVELOPMENT_TEAM=$BEAR_APPLE_TEAM_ID" \
    "${signing[@]}"
verify_app "$archive/Products/Applications/BearPDF.app"
if [[ -n "$options" ]]; then
    xcodebuild -exportArchive -archivePath "$archive" \
        -exportPath "$output" -exportOptionsPlist "$options"
    scratch=$(mktemp -d)
    trap 'rm -rf "$scratch"' EXIT
    ditto -x -k "$output/BearPDF.ipa" "$scratch"
    verify_app "$scratch/Payload/BearPDF.app"
fi
