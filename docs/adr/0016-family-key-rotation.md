# 0016 – Family key rotation and recovery sheets

- Status: proposed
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
