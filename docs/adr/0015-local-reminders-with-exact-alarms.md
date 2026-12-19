# 0015 – Local reminders with exact alarms and a high-importance channel

- Status: proposed
- Date: 2026-12-19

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

## Proposed decision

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
