# 0015 – Local reminders with exact alarms and a high-importance channel

- Status: accepted
- Date: 2026-12-25

## Context

Spike [#3](https://github.com/mentalibra/mentalibra/issues/3) scheduled
reminders with the Tauri notification plugin, which uses
`AlarmManager.setExactAndAllowWhileIdle` (no Google services, ADR 0007).
First real-device run on the Xiaomi Mi 8 Lite (MIUI 12, Android 10,
unplugged, autostart on, battery unrestricted):

| Reminder | Result |
| --- | --- |
| 2 min | arrived, screen off, app untouched |
| 30 min | arrived |
| 8 h | arrived |
| 24 h | unknown: battery ran empty before the check |

Exact delivery times were not read. The notification did not turn the
screen on: the plugin posts on channel `default` with default importance.

## Decision

- Reminders are scheduled **locally on each device** from the synced data
  with exact alarms (`USE_EXACT_ALARM` / `SCHEDULE_EXACT_ALARM`), re-scheduled
  after reboot and after every sync. They never depend on push (ADR 0012).
- Reminders use **their own notification channel with high importance**
  (sound, heads-up, screen on), separate from quiet channels such as the
  morning summary. Quiet hours are applied by our scheduler (#48), not by
  lowering the channel.
- Setup checks the battery setting on vendors that kill apps (Xiaomi,
  Huawei, Samsung) and links to it (#114).
- Windows: own scheduler, since the plugin does not schedule there (#33, #48).

## Still open

- Repeat the 24 h run on a fully charged phone and note exact times
  (pass: within ±1 minute).
- Same test on the Motorola (stock-like Android 14+).

## Consequences

- #33 and #48 get the high-importance channel as an acceptance criterion.
- If the 24 h repeat fails on MIUI even with the battery exception, the
  setup must say so plainly for that vendor.

## Added while building (#33, #47, #48, #49)

- **There is only one alarm, and it carries nothing.** The notification plugin
  keeps the title and text of everything it schedules unencrypted. Our alarm
  only wakes the app, which then reads the encrypted household and decides what
  is due. Afterwards it sets the next alarm.
- The alarm is worked out again after every change, every sync, a restart of
  the phone, an update of the app and a change of the time or time zone.
- Android uses up an alarm before the app has done anything. So the first thing
  the app does then is to set a spare alarm for a quarter of an hour later. It
  goes as soon as the next real alarm is set. Every hour a job without any condition looks
  after the alarm as well, because Android can remove it without a word.
- Something counts as shown only if Android took the notification. Without the
  permission it stays due.
- The device remembers what it has shown during the last day. An entry that
  arrives from another device up to an hour after its time still reminds.
- What a person wants to be reminded of lies in the family area, so it applies
  to all their devices. Whether one device stays silent is kept on that device.
- Private entries can only be read while the private area is open. Until then
  the device keeps their times, encrypted and without titles, so the
  notification can only say that something private is due.
- On Windows a thread waits for the alarm, so reminders come only while the app
  runs.
- Before the first unlock after a restart of the phone nothing rings: until then
  Android keeps the files of the app closed. Afterwards comes what still counts.
