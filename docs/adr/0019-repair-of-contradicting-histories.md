# 0019 – Repair of contradicting histories

- Status: accepted
- Date: 2026-12-25

## Context

Automerge names every change by its author and a number and expects each name to be used once. The app keeps to that by drawing a new author whenever it loads an area. If two different changes share a name anyway, Automerge refuses to merge the two versions, today and forever. Devices that hold different versions would never sync again.

## Decision

- Keep the changes of both versions and give one of the contradicting changes a new author. Its later changes and everything that refers to them follow. No content is dropped.
- The rule depends only on the changes, not on who syncs first or with whom. The change with the smaller fingerprint keeps its name. A fingerprint is a hash of what a change says, without its author, number and parents, so it survives renames further up. The new author is a hash of the old author and the fingerprint.
- Contradictions with none before them are resolved first. If they wait for each other, the smallest name goes first. This repeats until none is left. After as many rounds as there are changes it gives up and refuses the other version.
- If a sync meets a contradiction, both devices send each other their whole version of that area and merge on their own. The version of the sync protocol rises to 3.
- The repair needs no answer from a person. "Today" mentions it, without naming a device: the device a contradiction arrives through is often not the one that wrote it.
- The checks of received areas stay the same. A version that changes the founding of the household is still refused.

## Consequences

- Devices that hold different versions find together again by themselves, whatever order they sync in.
- If both versions changed the same value, one of them wins, as with any two changes at the same time.
- Several contradictions that build on each other can, in rare cases, leave an entry twice or hide a change. The data is still in the document.
- A repair reads the whole history of the area. The usual sync does not get slower.
- Devices with an older build cannot sync with this one.

## Rejected

- **One device takes over the version of the other.** Somebody would have to choose, and two devices that do it at the same time only swap sides.
- **A new family document.** It needs a person to start it, every time.
- **A signature on every change.** It would prevent contradictions and name their author, but it changes the whole sync, and it would not help devices that already hold different versions.
