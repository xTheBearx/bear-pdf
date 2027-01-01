#!/usr/bin/env bash
# Check document transfers without an Android SDK or device.
set -euo pipefail
cd "$(dirname "$0")"
classes=$(mktemp -d)
trap 'rm -rf "$classes"' EXIT
java com.sun.tools.javac.Main -Werror -Xlint:all -d "$classes" \
  src/main/java/org/beardesign/pdf/{Transfers,Exchange,Ticket,Watchdog}.java \
  tests/{TransfersTest,WorkerTest}.java
java -cp "$classes" org.beardesign.pdf.TransfersTest
java -cp "$classes" org.beardesign.pdf.WorkerTest
