# 0016 – Family key rotation and recovery sheets

- Status: accepted
- Date: 2026-12-20

## Context

Removing a device ends its sync access. Changing the family encryption key also protects future encrypted family files from anyone who still holds the old key. Existing printed recovery sheets must remain valid.

## Decision

- Save the device removal with a fresh family key wrapped for the remaining devices. During sync, use the highest key version and break ties with the smaller device ID. Key changes written by a device that was removed since then do not count, so a lost device cannot block later changes. If the merged document has different recipients, make a newer key for the current devices.
- Derive a separate recovery encryption key from the existing code and the sheet ID. A legacy sheet needs its five lines once so the app can verify the code and store the public encryption key. The sheet ID and printed digits stay the same. A newly confirmed sheet already has the public key.
- Save the old and new family keys before replacing the family file. Select the key that authenticates the file on restart. After the new file is saved, keep the new key and remove the old one.

## Consequences

- Remaining devices need a build that supports rotation to adopt the new key.
- A removed device can keep data it previously read. Offline devices learn about removal when they next sync.
- The private area keeps its own key. This change rotates the family key.

## Addendum, 2026-12-23: a sheet ends with the device that confirmed it

- A sheet records which device confirmed it. Once that device is removed, the sheet no longer counts: no device calls its address, and key rotations no longer wrap a key for it. Sheets confirmed before this change have no such record and keep counting.
- This replaces, for those sheets, the promise above that a printed sheet survives every key rotation. Whoever removes a device has to assume that its person kept a copy of the sheet.
- After any removal since the current sheet was made, "Today" suggests a new sheet on every device. Until a new test line is confirmed, the old sheet keeps counting unless its own creator was removed.
