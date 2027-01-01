#!/usr/bin/env bash
# Check document transfers without an Android SDK or device.
set -euo pipefail
cd "$(dirname "$0")"
classes=$(mktemp -d)
trap 'rm -rf "$classes"' EXIT
src=src/main/java/org/beardesign/pdf
java com.sun.tools.javac.Main -Werror -Xlint:all -d "$classes" \
  "$src"/{Transfers,ProviderIO,PendingOpen,PrivateCache,Exchange,Ticket,Watchdog}.java \
  tests/{TransfersTest,ProviderTest,WorkerTest}.java
java -cp "$classes" org.beardesign.pdf.TransfersTest
java -cp "$classes" org.beardesign.pdf.WorkerTest
java -cp "$classes" org.beardesign.pdf.ProviderTest
