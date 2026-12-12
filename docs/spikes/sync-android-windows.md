# Spike #1 – Sync one entry between Android and Windows

Issue: [#1](https://github.com/mentalibra/mentalibra/issues/1)

## What was built

- `crates/sync`
  - `frame`: wire format, one length-prefixed Automerge sync message per frame;
    an empty frame means "nothing more to send". Frames above 16 MiB are refused.
  - `session`: I/O-free sync loop. Peers take turns; a session ends when both
    the last frame sent and the last frame received were empty. A frame budget
    stops a misbehaving peer.
  - `stream`: runs a session over any byte stream. The document lock is never
    held across network waits.
  - `peer`: `SyncNode`, an iroh endpoint with the ALPN `mentalibra/sync-spike/0`.
    It answers incoming sessions and starts sessions with `sync_with(peer)`,
    reporting connect time, total time and whether the path was direct or via
    a relay.
  - `spike`: the single test entry (one text value in an Automerge document).
- App: page **Sync test** (link at the bottom of the start screen) with the
  device ID, the test entry, a field for the other device's ID and the
  measurements of the last sync. A device that is synced *by* another device
  updates its entry immediately (event `sync-spike-changed`).

### Network setup

The app uses iroh's n0 defaults: public relay servers run by n0 and DNS
address lookup (`iroh.link`). Relays only forward end-to-end encrypted QUIC
packets and are only used until hole punching finds a direct path, or when no
direct path exists (often on mobile data). This keeps the spike simple; own
relays, mDNS for networks without internet and the question whether n0's
infrastructure is acceptable at all go into the ADR for issue #8.

### Spike shortcuts (not for M1)

- The device key and the entry are stored **unencrypted** in the app data
  folder, so the device keeps its ID across restarts. Do not type real family
  data into the test entry. Encrypted storage: issue #12.
- Any device that knows the ID can sync. Pairing and access rules: #13, #14.
- Sync only runs when the button is pressed. Automatic triggers: #15.
- The ID is a 64-character hex string; copy it via a messenger or e-mail
  to yourself. QR pairing: #21.

## Automated tests

`cargo test -p mentalibra-sync` covers the frame format, the session loop
(both directions, concurrent edits, finishing rules, frame budget, invalid
messages) and two real iroh endpoints syncing over loopback without internet.
`cargo mutants` finds no missed mutants in the crate.

## How to test on real devices

1. Install the test builds from the CI run of the pull request (artifacts
   `mentalibra-windows-debug` and `mentalibra-android-debug`), or from the next
   nightly.
2. Open **Sync test** on both devices. Send the laptop's ID to the phone (for
   example by messenger) and paste it into "ID of the other device".
3. Same Wi-Fi:
   1. Phone: type a text, press **Sync now** → the laptop shows the text.
   2. Laptop: paste the phone's ID, change the text, **Sync now** → the phone
      shows it.
   3. Note connect time, total time and path for 5 syncs each way.
4. Mobile data: switch the phone's Wi-Fi off and repeat step 3.
5. Optional: change the text on both devices while apart, then sync; both must
   end up with the same text.

## Results

Measured on 2026-12-12 with the nightly build: Dell XPS (Windows 11) and a
Motorola Edge 50 Neo (Android). Sync worked in both directions on Wi-Fi and
on mobile data; the table shows one sync started on the phone per setup.

| Setup | Direction | Connect (ms) | Total (ms) | Path | Notes |
| --- | --- | --- | --- | --- | --- |
| Same Wi-Fi | phone → laptop | 226 | 398 | direct | works both ways |
| Mobile data | phone → laptop | 256 | 571 | via relay | works both ways |
| Loopback (CI) | both | – | – | direct | automated test, checks correctness only |

Result: well under a second even through a relay. The spike passes; the
low-end test phone and concurrent edits (step 5) are still open.
