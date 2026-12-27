# 0012 – Waking phones and syncing in the background without Google

- Status: accepted
- Date: 2026-12-19

## Context

ADR 0007 rules out Firebase Cloud Messaging. Phones must still learn about
changes from other household members soon, and reminders must fire on time.

Spike [#4](https://github.com/mentalibra/mentalibra/issues/4) woke a phone
via UnifiedPush with the ntfy app as distributor. The sending device POSTs an
**empty** message; the push carries no household data.

| Case | Delay | Notes |
| --- | --- | --- |
| Wi-Fi, app closed | under 1 min | |
| Mobile data | same second | |
| Idle 1 h | – | pending |

Spike [#3](https://github.com/mentalibra/mentalibra/issues/3) (exact local
reminders after 24 h idle) is still being measured. The Xiaomi test phone
(MIUI) is known to kill background apps unless battery optimization is off.

## Options

1. **UnifiedPush with a distributor app** (ntfy, or others the person has).
   Fast, battery-friendly, free software. Needs an extra app; signals pass a
   ntfy server (`ntfy.sh` by default) that sees only timing and IPs.
2. **Own foreground service** keeping an iroh connection open. No extra
   app, but a permanent notification, more battery, and vendors still kill it.
3. **Periodic sync** with Android's WorkManager (at least every 15 minutes,
   often later in Doze). No extra app, slow.

## Decision

Layered, every layer optional except the first two:

1. **Reminders are local.** Each phone schedules its own exact alarms from
   the synced data (#3, #33, #48). They never depend on a push.
2. **Periodic sync** (WorkManager) and sync on app start and network change
   (#15) as the baseline that always works.
3. **UnifiedPush as an optional accelerator.** The setup shows a skippable
   step "Faster updates: install ntfy" if no distributor is installed. Each phone's endpoint is stored in the
   encrypted household document; a device that makes a change sends an empty
   wake signal to the other phones' endpoints. The ntfy server can be
   changed (own ntfy on the v2 server peer).
4. **No foreground service by default.** An app-internal "always
   connected" service (as Signal does without Google services) would cost
   battery, need a permanent notification, still be killed by some vendors,
   and duplicate what one shared distributor does for all apps. Possibly
   later as an opt-in for people who do not want ntfy.
5. On vendors with aggressive battery killing (Xiaomi, Huawei, Samsung), the
   setup shows how to allow unrestricted battery use.

## Still open

- Idle 1 h wake test (#4) and 24 h reminder test (#3), Xiaomi included.
- Wake → sync end to end (needs #15).

## Consequences

- No Google services; works on GrapheneOS/LineageOS and F-Droid builds.
- Without a distributor, changes from others arrive within minutes rather
  than seconds; reminders are unaffected.
- Wake signals can be rate-limited and bundled per device to save battery.

## How it is built (M3)

- Each phone keeps its address in the family area and signs it with its device
  key. Other devices use only an address that the phone itself has signed,
  and never go back to an older one.
- After a sync, a device wakes every phone that could not be reached and lacks
  one of its changes. Changes in a personal area wake only the person's own
  phones.
- A phone gets at most one signal a minute from each device, and answers with
  at most two syncs a minute, no matter how many arrive.
- Signals go only to public addresses over HTTPS, without following redirects.
