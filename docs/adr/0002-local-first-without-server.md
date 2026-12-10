# 0002 – Local-first, encrypted, equal devices without a server

- Status: accepted
- Date: 2026-12-10

## Context

Family data (health, authorities, wellbeing, relationships) is highly sensitive. At the same time, the phones and computers of a household should stay in sync.

## Decision

- Data lives only on the household members' devices and only in encrypted form; no plaintext is written to storage.
- All devices are equal. No device has a primary or server role; each one can keep working on its own.
- Work such as AI jobs or mail and calendar sync is taken over by a suitable device that is currently awake, with a lease timeout and fallback to the device that created the job. Private jobs only run on that person's own devices.
- A dedicated server (a home computer or a VPS) may become an **optional** additional peer from v2 on, never a requirement.

## Consequences

- Sync only happens when at least two devices are reachable at the same time.
- Waking an Android device in real time needs a push distributor (UnifiedPush/ntfy) carrying a content-free signal.
