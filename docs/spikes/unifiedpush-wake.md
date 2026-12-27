# Spike #4 – Wake a phone via UnifiedPush and ntfy

> The plugin and the page of this spike are gone. How the app does it now is in
> [ADR 0012](../adr/0012-wake-and-background-sync-without-google.md).

Issue: [#4](https://github.com/mentalibra/mentalibra/issues/4)

## What was built

- `plugins/unifiedpush`: a small Tauri plugin (Rust + Kotlin) around the
  [UnifiedPush Android connector](https://unifiedpush.org/developers/android/)
  3.3.6 (Apache-2.0, Maven Central). It uses Tink (Apache-2.0) for Web Push
  decryption and no Google Play Services, so it passes the CI guard of #2.
  - `register`: picks the distributor (asks if there are several) and
    registers; the endpoint URL arrives a moment later.
  - `status`: distributor, endpoint, last error and the last 20 wake signals.
  - `unregister`.
  - `WakeService` receives the signals. It ignores their content, records the
    time and shows a notification "Wake signal received at …". In the real
    app this is where a sync starts (#15).
- App: page **Wake test** (link on the start screen).
  - *Receive on this phone*: register, copy the endpoint.
  - *Send from this device*: paste the phone's endpoint and send. The app
    POSTs an **empty body** (with `TTL: 86400`) to the endpoint, so the push
    message contains no household data at all.

```
Dell (Mentalibra)  --empty POST-->  ntfy server  --push-->  ntfy app on the phone
                                                              |
                                              wakes Mentalibra (WakeService)
```

## Infrastructure note

With the ntfy app's default server, signals go through `ntfy.sh`. Only an
empty message and the time pass through it; the endpoint URL is a random
topic. For v2 the optional server peer can run its own ntfy (ADR 0002).
Users without a distributor app fall back to periodic sync plus local
reminders (#3).

## Not covered yet

- "Phone wakes **and syncs**": the wake is measured here; starting the sync
  from `WakeService` needs the sync from #1 and the triggers of #15.
- The endpoint is copied by hand; later it travels inside the encrypted
  household document so that every device knows every phone's endpoint.

## Measure on real devices

1. Install ntfy on the phone (F-Droid or Play), open it once.
2. Install the Mentalibra test build on the phone and the Dell.
3. Phone: **Wake test** → **Register** (choose ntfy if asked) → wait until
   the endpoint shows → **Copy**, send it to the Dell (e.g. by e-mail to
   yourself).
4. Close Mentalibra on the phone (swipe it away) and turn the screen off.
5. Dell: **Wake test** → paste the endpoint → **Send wake signal**. Note the
   sent time; the phone should show "Wake signal received at …".
6. Repeat after the phone has been idle for an hour, and once on mobile data.

| Case | Sent | Received | Delay | Notes |
| --- | --- | --- | --- | --- |
| Wi-Fi, app closed | 12:08:5x | 12:08:54 | a few seconds | Motorola Edge 50 Neo, ntfy (ntfy.sh), sent from the Dell |
| After the night (13.12. ~10:00) | | | arrived | phone was used now and then, so not a strict idle test |
| Mobile data | 12:10 | 12:10 | < 1 s | same second |

Measured on 2026-12-12. Question from the test: can the distributor be built
into the app instead of a separate ntfy install? Only by keeping our own
foreground connection (more battery, a permanent notification); UnifiedPush's
"embedded distributor" uses Google FCM and is ruled out by ADR 0007. To be
decided with the sync triggers (#15): recommend a distributor app, fall back
to periodic sync.
