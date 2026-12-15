# Spike #3 – Local reminders survive 24 h of Android idle

Issue: [#3](https://github.com/mentalibra/mentalibra/issues/3)

## What was built

- The official [Tauri notification plugin](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/notification)
  (MIT/Apache-2.0). On Android it schedules with `AlarmManager` and posts
  with `NotificationCompat`; its dependencies are AndroidX, Material and
  Jackson only, so no Google services (ADR 0007 / #2).
- Reminders are scheduled with `allowWhileIdle`, which the plugin turns into
  `AlarmManager.setExactAndAllowWhileIdle(RTC_WAKEUP, …)` when exact alarms
  are allowed, otherwise `setAndAllowWhileIdle` (inexact, may be late).
- Permissions in the manifest:
  - `USE_EXACT_ALARM` (Android 13+, granted at install for calendar and
    reminder apps, cannot be revoked by the user),
  - `SCHEDULE_EXACT_ALARM` up to Android 12,
  - from the plugin: `POST_NOTIFICATIONS` (asked at runtime on Android 13+),
    `RECEIVE_BOOT_COMPLETED` (re-schedules after a reboot), `WAKE_LOCK`.
- App: page **Reminder test** (link on the start screen). "Start test"
  schedules reminders 2 min, 30 min, 8 h and 24 h ahead. Each notification
  names its planned time; the page shows whether Android still holds each
  one (`pending()`), so a reminder dropped early shows as "missing".
- Logic for planning and status is in `src/lib/spike/reminders.ts` with tests.

### Android APIs used

| Purpose | API |
| --- | --- |
| Fire at an exact time, also in Doze | `AlarmManager.setExactAndAllowWhileIdle` with `RTC_WAKEUP` |
| Fallback without exact-alarm permission | `AlarmManager.setAndAllowWhileIdle` |
| Survive reboot | `BOOT_COMPLETED` receiver of the plugin |
| Show the notification | `NotificationManagerCompat` on channel `default` |

WorkManager is not used: it is meant for deferrable work and does not
guarantee a time, so it suits background sync (#15), not reminders.

## Not covered

- On Windows the plugin shows notifications right away but does not
  schedule them; Windows reminders need our own scheduler (#33, #48).
- Some vendors (Xiaomi, Huawei, Samsung "deep sleep") kill apps beyond what
  stock Android does. If a reminder goes missing there, check the app's
  battery setting ("unrestricted") and note the vendor in the results.

## Measure on real devices

1. Install the test build, open **Reminder test**, allow notifications and
   press **Start test**.
2. Wait for the 2-minute reminder with the screen off to check the setup.
3. Put the phone down unplugged and do not touch it until the 24-hour
   reminder (for a quicker Doze check, with USB debugging:
   `adb shell dumpsys deviceidle force-idle`).
4. For each reminder note the time Android shows on the notification.

| Device | Android | 2 min | 30 min | 8 h | 24 h | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| Phone 1 | | | | | | |
| Phone 2 | | | | | | |
| Low-end test phone (Mi 8 Lite, MIUI 12) | Android 10 | arrived | arrived | arrived | unknown | started 2026-12-12 ~20:45, unplugged, autostart on, battery "no restrictions"; exact times not read; the battery ran empty before the 24 h reminder could be checked | |

Findings from the first run (Mi 8 Lite):

- The 2, 30 minute and 8 hour reminders arrived with the screen off and the
  app untouched, despite MIUI. The 24 hour one is unknown; repeat with the
  phone charged to 100 % and read the time in the notification shade.
- The reminder did not turn the screen on: the plugin posts on the channel
  `default` with default importance. Real reminders need a channel with high
  importance (sound, heads-up).

Deviation in minutes (`+` = late). The spike passes if all reminders
arrive within ±1 minute, or the deviation is measured and explained.
