# 0022 – A background area for each person that opens without the app PIN

- Status: accepted
- Date: 2026-12-26

## Context

Calendars of an account are fetched while nobody uses the app. That takes credentials, and notes about what was fetched already. There was no place for either:

- Everybody in the household reads the family area. An app password opens all calendars of an account, also the private ones.
- The private area is closed until somebody types the app PIN. Nothing would arrive on a device that lies on the shelf.
- Kept on one device only, every device would need its own sign-in, and the devices could not divide the work.

## Decision

- Every person has a third area, the **background area**. Only their own devices get it. It opens without the app PIN, protected like the family area by the key store of the system.
- **Everything is derived from the personal key** with HKDF, one purpose each: the identifier of the area, its key, and a key pair for an inbox. All own devices have the personal key, so nothing has to be handed over, and two devices never come up with different keys. The personal key cannot be calculated from what is derived. The purposes and the way of deriving never change.
- The keyring has only what is needed without the PIN: the key of the area and the **public** half of the inbox. The secret half is derived while the private area is open, and never stored. The public half never comes from a document: another device could put its own there and read along.
- `SyncRules` decides who gets the area, with the device log and the proven key of the connection. Having the key of the area is not enough. A device that joins does not get it in the approval, it derives the keys and syncs.
- Every device creates the area on its own, when it is unlocked for the first time. So the values that identify an area may come from several devices here, as long as **all** of them are the same. Family area and private area stay strict: one write by one device.
- A damaged file is renamed and kept, and the area starts empty. The other own devices fill it again. A file that cannot be read at all, or that a newer app wrote, stays where it is.
- Whatever goes wrong with this area never keeps anybody from opening the app. It is tried again the next time.
- Tasks, events and lists never go there: `AreaSelection` does not know the area.

## Alternatives

- **Draw the keys at random** and pass them on. Two devices that have not met yet would each draw their own.
- **Open the private area without the PIN.** Then the PIN would protect nothing.
- **Credentials in the family area.** Every member could read all calendars of the account.

## Consequences

- Whoever has an unlocked device **and** gets at its key store can read the background area, but not the private one.
- A removed device keeps what it had. Another own device that has not heard of the removal yet may still sync with it. Passwords of accounts have to be changed where they were given out. The personal key does not change with a removal ([0016](0016-family-key-rotation.md)).
- After a recovery with the sheet, the person has a new personal key and so a new, empty background area.
- The keyring has a new format (5). Older ones are read and completed. An earlier version of the app does not open a keyring of this format.
- What was deleted stays readable in the history of the area. Credentials therefore get files of their own once accounts exist.

## Addition: the inbox (2026-12-28)

What a private calendar brings while the private area is closed waits in the background area, sealed with the public half of the inbox key.

- One entry for each file on a server: its identifier is worked out from the calendar and the address of the file, and checked when it is opened. It has a single value, so that the parts of two versions never mix. A new version replaces the old one, also if another device removes the old one at the same time. Only exactly what was taken over is removed, not the same version sealed once more.
- Which version is the newest is not decided here. A slow device may replace a newer version with the older one it fetched. Before anything is taken over, the version has to match the one last seen on the server; otherwise the file is fetched again. The version alone does not say that everything arrived: an incomplete content has to be fetched again even if the version stays the same.
- Sealed like a key for a device ([0016](0016-family-key-rotation.md)): X25519 with a new key pair for each entry, HKDF, XChaCha20-Poly1305, with a purpose of its own. The entry is bound to its area and its place. Which calendar and which version it is can be read by the own devices, and has to match what is sealed.
- The content is filled up to whole kilobytes, so its size tells little. What can be read anyway, like the version, is not filled up.
- That an entry opens does not prove who sealed it: whoever has the public half can do that. Before anything is taken over, it has to belong to a calendar that is private here. A removed device can still slip in, bring back or remove entries through another own device that has not heard of the removal yet, like everything else in this area. It cannot read what others sealed, but it can make up an entry that looks genuine, even with the current version.
- An entry that cannot be read, because it is damaged or because a newer app wrote it, is reported and stays until the file is fetched again.
- What was removed stays in the history of the area, sealed. It cannot be read without the personal key, but it takes up space.

## Addition: private feeds (2026-12-29)

A calendar behind a link can be only for one person. The feed, its link and its job are in the background area, its events in the private area. The others see nothing of it, not even that somebody is busy.

- What a run brings always goes through the inbox, also while the private area is open. A second way would be a second place where something could leak.
- The **version** of a feed is worked out from the events the household keeps of it and from whom they are about, not from the file: many servers write the current time into it. Nothing goes into the inbox while the version stays the same.
- The entry and the version loaded last are saved at once, and only if the feed still is as it was before it was fetched. So a slow device cannot replace what a faster one brought, as far as it has heard of it. If two devices were apart, an older version may win until the next time the feed is fetched.
- The background area says which version was loaded last, the private area which one was applied. The events are taken over only if everything that waits has the same content and the version loaded last. Two devices may have sealed the same content, each on its own. The version is worked out once more from what was in the entry: what it says about itself may be wrong. If two devices applied different versions at the same time, both marks show, and the feed is fetched again: their events may be mixed. The same happens to entries that cannot be read.
- First the events are saved, then the entry is removed. If the private area is locked before the events are saved, or the feed has changed by then, the entry stays. If the app is closed between the two, the next time does the same again.
- A job loads only a feed of its own area. Other members can write any identifier into the family area. If a shared feed has that of a private one, the private one counts, and the shared one is not shown.
- Private area and background area may arrive in any order. So private events are removed only if their feed is marked as removed, never because it is unknown.
- Backups do not contain the background area. Events of private feeds are left out when a household is restored: nobody could change or remove them.
- Everything that ever waited stays in the history of the background area on all own devices, sealed. One entry has at most 2 MB. A calendar with 300 events takes about 70 KB for each change.
- One sync message holds at most 16 MB (limit of all areas). A device that has missed more than that of the background area cannot catch up any more. Splitting large messages is still to be done.
- What reminders know of private times is as of the last time the private area was open on that device. If a private feed is no longer to remind, a locked device may still remind of what it knew.
