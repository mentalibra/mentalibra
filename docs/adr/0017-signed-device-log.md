# 0017 – A signed device log decides who belongs to the household

- Status: accepted
- Date: 2026-12-24

## Context

No server knows the members of a household. Every device has the same rights, may be offline for weeks and hears of changes in any order. Still, all devices have to agree on who belongs to the household, and a removed device must stay out. A shared document that every device may edit cannot answer that, because it does not tell who wrote what, or what the writer knew.

## Decision

- The devices of a household and its recovery sheet are kept in a **device log**, outside the family document. Its entries are founding, adding a device, removing devices and replacing the sheet. Each one is signed by the device that wrote it, names the entries its author knew, and is never changed. A joining device signs its consent, so nobody can add a device without it.
- `DeviceLogRules` works out from the whole log who is active. The order in which entries arrived never matters. An entry counts only if its author was active in the state it knew. Whoever was let in only by a removed device, without the remover knowing, leaves with it.
- Entries alone never make a device active again. A device that comes back pairs again with new keys.
- If two removals contradict each other, no rule can tell who is right: a stolen device could write the same entries as the honest one. The devices involved are suspended, and the app asks the person. The answer counts on that device only. A new device takes over the answers of the device that lets it in.
- Devices exchange the log before any area. Only active devices get areas, and the private area goes only to devices of the same person according to the log. Entries of an unknown kind are kept and passed on. If they may concern access, no area is exchanged until the app was updated.
- A family key update is signed, too. Its version is counted from the log instead of chosen, it goes to exactly the active devices and the valid sheet, and its author must have known every removal. Nobody issues a key while a removal is disputed.
- A device whose person has not answered yet exchanges nothing with the devices involved, and a sheet confirmed in the meantime opens nothing before the answer.

This replaces from [ADR 0016](0016-family-key-rotation.md) how recipients and versions of a family key are determined, and where a sheet records its creator. Its order of saving and the end of a sheet together with its creator stay.

## Alternatives

- **An existing library.** `p2panda-auth` lets both of two contradicting removals count, so one stolen device could remove everybody through a device that was offline. Keyhive was not ready for use.
- **The older device wins.** Then a stolen first device would always win.
- **One device decides for all.** Contradicts [ADR 0002](0002-local-first-without-server.md): no device has a main role.

## Consequences

- Every change of the household can be traced to a device.
- The log only grows. The size of an entry and of a delivery is limited, the number of entries is not, because a limit could hold up a removal. A device that writes unusually many is named under "Today".
- An offline device hears of a removal with its next sync.
- An active device may still add and remove others. That is intended, since all have the same rights.
- Households founded before this change have no log and must be founded again.
