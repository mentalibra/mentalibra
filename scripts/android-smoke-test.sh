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
# The start page logs this marker once it has rendered; debug builds forward
# WebView console messages to logcat. WebView text is often missing from
# uiautomator dumps, so the marker is the reliable signal.
if ! grep -q "mentalibra:start-screen-rendered" "$out/logcat.txt"; then
  echo "The start screen did not render. WebView and Tauri log lines:" >&2
  grep -iE "Tauri|Console|chromium|WebView" "$out/logcat.txt" | tail -n 60 >&2 || true
  exit 1
fi
echo "The app runs and shows its start screen without Google Play Services."

# The regular sync must also work while the app is closed: in a process that
# has never seen a page, and then handing over to the app (ADR 0012).
marker="mentalibra:background-sync-finished"
fail() {
  echo "$1" >&2
  adb shell dumpsys jobscheduler "$pkg" > "$out/jobs.txt" || true
  grep -iE "mentalibra|WM-|AndroidRuntime|DEBUG  " "$out/background-logcat.txt" | tail -n 80 >&2 || true
  exit 1
}
# Waits until the marker shows up in the log, at most $1 seconds.
wait_for_marker() {
  for _ in $(seq "$1"); do
    adb logcat -d > "$out/background-logcat.txt"
    if grep -q "$marker" "$out/background-logcat.txt"; then return 0; fi
    sleep 1
  done
  return 1
}

close_app() {
  adb shell input keyevent KEYCODE_HOME
  sleep 5
  adb shell am kill "$pkg"
  for _ in $(seq 20); do
    if ! adb shell pidof "$pkg" > /dev/null; then return 0; fi
    sleep 1
  done
  fail "The app could not be closed."
}

wait_for_marker 60 || fail "The first sync did not run while the app was open."
# A test build finds nothing, but the way there has to work on its own.
marker="mentalibra:update-check-finished"
wait_for_marker 60 || fail "The app did not look for an update."
marker="mentalibra:background-sync-finished"

adb root
adb wait-for-device
close_app

# Android runs the job at most every 15 minutes, so move the clock.
adb logcat -c
adb shell settings put global auto_time 0
adb shell "date @\$((\$(date +%s) + 1800))"
job_line="$(adb shell dumpsys jobscheduler | grep -E "JOB .*$pkg/androidx\.work" | head -n 1)"
job_id="$(echo "$job_line" | sed -nE 's|.*JOB [^ ]*u[0-9]+[a-z]+[0-9]+/([0-9]+):.*|\1|p')"
namespace="$(echo "$job_line" | grep -oE "androidx\.work\.systemjobscheduler" | head -n 1 || true)"
echo "Job: $job_line"
[ -n "$job_id" ] || fail "Android knows no job for the regular sync."
adb shell cmd jobscheduler run -f ${namespace:+-n "$namespace"} "$pkg" "$job_id" || true
wait_for_marker 60 || fail "The sync did not run while the app was closed."

background_pid="$(adb shell pidof "$pkg")"
adb shell am start -W -n "$pkg/.MainActivity"
sleep 15
adb logcat -d > "$out/background-logcat.txt"
if [ "$(adb shell pidof "$pkg")" != "$background_pid" ]; then
  fail "The app did not survive being opened after a sync in the background."
fi
grep -q "mentalibra:start-screen-rendered" "$out/background-logcat.txt" \
  || fail "The start screen did not render after a sync in the background."
echo "The regular sync runs while the app is closed."

# A reminder must also come while the app is closed (ADR 0015). The receiver
# belongs to the app alone, so only root may play the alarm here.
marker="mentalibra:alarm-rang shown=true"
adb shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS || true
close_app
adb logcat -c
adb shell am broadcast --include-stopped-packages \
  -a "$pkg.TEST_REMINDER" -n "$pkg/.ReminderReceiver"
wait_for_marker 60 || fail "The alarm did not ring while the app was closed."
adb shell dumpsys notification --noredact > "$out/notifications.txt"
grep -q "NotificationRecord.*pkg=$pkg" "$out/notifications.txt" \
  || fail "The reminder rang but shows no notification."
# Without a household nothing is due, and the app must get along with that.
marker="mentalibra:alarm-rang shown=false"
adb shell am broadcast -a "$pkg.REMIND" -n "$pkg/.ReminderReceiver"
wait_for_marker 60 || fail "The alarm did not ring without a household."
if grep -q "FATAL EXCEPTION" "$out/background-logcat.txt"; then
  fail "The app crashed when the alarm rang."
fi
echo "Reminders come while the app is closed."
