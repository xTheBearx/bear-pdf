#!/bin/bash
# Run unit and UI regressions on a trusted physical iPhone or iPad.
set -euo pipefail
cd "$(dirname "$0")"
: "${BEAR_APPLE_TEAM_ID:?Set BEAR_APPLE_TEAM_ID to your development team}"
: "${BEAR_IOS_UDID:?Choose the test device using BEAR_IOS_UDID}"
if [[ ! "$BEAR_IOS_UDID" =~ ^[a-fA-F0-9-]+$ ]]; then
    echo "Invalid device ID." >&2
    exit 1
fi
bash prepare.sh
mkdir -p build
results=$(mktemp -d "$PWD/build/DeviceTests.XXXXXX")
echo "Device results will be written to $results/Tests.xcresult"
xcodebuild test -project BearPDF.xcodeproj -scheme BearPDF \
    -destination "platform=iOS,id=$BEAR_IOS_UDID" \
    -resultBundlePath "$results/Tests.xcresult" \
    "DEVELOPMENT_TEAM=$BEAR_APPLE_TEAM_ID" CODE_SIGN_STYLE=Automatic
