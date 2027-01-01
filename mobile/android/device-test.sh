#!/usr/bin/env bash
# Exercise installed debug and instrumentation APKs on one test device.
set -euo pipefail
result=$(adb shell am instrument -w -r \
    org.beardesign.pdf.test/org.beardesign.pdf.DeviceChecks)
printf '%s\n' "$result"
grep -q '^INSTRUMENTATION_RESULT: bear=passed[[:space:]]*$' <<< "$result"
