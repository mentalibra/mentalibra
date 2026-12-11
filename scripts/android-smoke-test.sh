#!/usr/bin/env bash
# Installs the app on a running emulator without Google Play Services and
# checks that it starts and renders its start screen.
#
# Usage: scripts/android-smoke-test.sh <app.apk> <output-dir>
set -euo pipefail

apk="$1"
out="$2"
pkg="org.mentalibra.app"
mkdir -p "$out"

if adb shell pm list packages | grep -q "com.google.android.gms"; then
  echo "This emulator image has Google Play Services; use an AOSP image." >&2
  exit 1
fi
echo "Emulator has no Google Play Services."

adb install -r "$apk"
adb logcat -c
adb shell am start -W -n "$pkg/.MainActivity"
sleep 25

adb logcat -d > "$out/logcat.txt"
adb exec-out screencap -p > "$out/screenshot.png"
adb shell uiautomator dump /sdcard/ui.xml || true
adb pull /sdcard/ui.xml "$out/ui.xml" || true

if ! adb shell pidof "$pkg" > /dev/null; then
  echo "The app is not running anymore." >&2
  grep -A 20 "FATAL EXCEPTION" "$out/logcat.txt" >&2 || true
  exit 1
fi
if grep -q "FATAL EXCEPTION" "$out/logcat.txt"; then
  echo "The app crashed:" >&2
  grep -A 20 "FATAL EXCEPTION" "$out/logcat.txt" >&2
  exit 1
fi
if ! grep -q "Nothing to do today" "$out/ui.xml" 2> /dev/null; then
  echo "The start screen did not render; see ui.xml and screenshot.png." >&2
  exit 1
fi
echo "The app runs and shows its start screen without Google Play Services."
