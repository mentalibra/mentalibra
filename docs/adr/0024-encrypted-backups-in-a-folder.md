# 0024 – Encrypted backups in a folder of the household's choice

- Status: accepted
- Date: 2026-12-27, extended on 2026-12-28 by the private area and the folder on Android, on 2026-12-30 by people who come back

## Context

The devices of a household are each other's copies, and the recovery sheet lets a new device in as long as one of them still works. If all of them are lost at once, everything is gone. There is no server that could keep a copy, and none is wanted.

## Decision

- **One file per backup, in a folder that somebody chooses on the device.** Any folder will do: one that a cloud storage copies, a network drive or a USB stick. On Android the dialog of the system also lists the folders that other apps offer. The app needs no permission for storage: it may only use the chosen folder, until somebody takes that back.
- **The recovery sheet opens what the household shares.** Every file gets a fresh key, wrapped for the public part of the sheet. Making a backup therefore needs neither the code nor the PIN and also works while the app is locked. Without a sheet that could open it, there is no backup.
- **The private area is a part of its own, for a personal sheet.** The recovery sheet belongs to the whole household and must not open anything private, and the app PIN is too short for a file that somebody can try at leisure. So everybody can make a sheet of their own. Its public part lies in the private area, where only the devices of this person read it. While that area is open, the app wraps its key for the sheet and keeps the result. That is why the area is also backed up while it is locked: the file holds it encrypted, as it lies on the disk. If the kept key does not fit the file, the backup has no private part until the area was open again, and the page says so.
- **Both parts are from the same moment and the same device.** They are read while nothing else is saved, carry the same random number, and the same device signs both. The private part always belongs to the person of that device. Whoever goes on as somebody else gets everything shared, but not the private area.
- **The file shows where it comes from.** The device that made it signs it, and the file holds the device log of that moment. When a sheet is made, the app seals the identity of the household with the code of the sheet. The device that replaced the sheet signs the seal, and a sheet counts only once its seal is saved. A file is only accepted if the seal fits, so nobody without the sheet can pass off an invented household.
- **Only what opens again counts as a backup.** Before writing, the app makes every check of opening that needs no code.
- **Files are never overwritten.** A new file is written under another name, read back and compared before it counts. Every device deletes only its own old files, never the last three that are whole. It remembers a digest of every file it wrote, so a file that was damaged later takes the place of no other one. After a new sheet, the newest file for the former one stays for 30 days.
- **On Android the folder holds documents, not files with a path.** Not every app can rename a document, so a new backup has its name from the start. It counts only after it was read back, like anywhere else. What cannot be read back is deleted. Backups are made while the app is open and after the regular sync in the background.
- **Once a day if something has changed, otherwise once a week.** Every device that makes backups notes the day in the family area, so that "Today" can mention it if none is known for two weeks.
- **Restoring founds a new household** with new keys and a new device log, filled with the former content. Background jobs start again, without what former devices had reserved. The entries keep their identifiers. Only the identifier of the person who restores changes, because it follows from the device key (ADR 0017), and every reference to it is rewritten. Lost devices do not belong to the new household. Everybody else joins again with an invitation.
- **Restoring brings the private area back with the personal sheet**, under a new key. Without it the area starts empty and can be filled later. The sheet still counts afterwards.
- **Whoever lost every device comes back as somebody new, and the household keeps who that is.** The identifier of a member follows from a device key (ADR 0017), so nobody can have the former one again. A member without a device can be invited as the same person, or be merged later with who they are today. The family area then says who followed whom, for good, because a device that was offline may go on naming the former one. Every device rewrites the references by itself after a sync and stops once nothing is left. That goes for its own private area, too.
- **Only the device log says who may be followed.** Any device can write into the family area. An entry counts only if the former member has no device and the other one has; circles and unknown members are ignored.
- **Private entries can be fetched from a file later**, with both sheets and only by the same person. The former private area has another history, so nothing is merged: entries that are in neither area now are copied, everything else stays. The former personal sheet and key are not taken over, and neither is what private feeds brought (ADR 0022).
- **The format has a number**, and the test `earlier_backup` restores files of earlier versions. The release pipeline runs it. Format 2 has a private part. A file without one still says format 1, so that earlier versions of the app open it.

## Consequences

- Whoever holds the file and its sheet reads everything in it. A new sheet protects only new backups. The app says so.
- The provider of the folder sees when a backup was made, how large it is and which files belong to the same device. The beginning of every file is readable: the identifier and the salt of the recovery sheet, both random. They show which files belong to the same sheet, and so to the same household, but not which one that is. The provider can hold back the newest file, but not read or forge one.
- Somebody who once belonged to the household can still make a file with a device from back then. The preview names the device and the person, and warns if the household had not agreed whether that device still belongs to it. Whether a device was removed later, or whether there is a newer backup, a single file cannot know. The preview says so.
- The vault is not in the backup yet. The app says so.
- The private part holds the key this device uses for the area. A former sheet with a file made for it therefore also opens later area files and the background area, for whoever copies those from a device of this person.
- Private entries count as a change, so the days of the backups and the size of the files show that something private was saved, but not what.
- Without the code on paper the app cannot check that the private part opens again. A private area larger than half of the limit of a file is left out, so that it never keeps the shared part from being backed up.
- A backup without a private part does not say why, and the app cannot tell whether somebody cut it off. Its owner sees on the page for backups whether the last one has it.
- After a new personal sheet, the other devices of the same person go on using the former one until the private area was open there. Older files open only with the sheet they were made for, and they are not deleted any earlier. The last file with a private part stays as long as its recovery sheet counts.
- If two devices of a person confirm a personal sheet at the same time, one of them counts. The page shows its number. Otherwise the sheet confirmed last replaces the one before.
- Recovery sheets of earlier versions have no seal. Such a household needs a new sheet before its first backup.
- A backup does not undo anything in a household that still exists, and a household on the device is never replaced.
- A damaged old file never counts as a whole one, but the app does not report it. It cannot open its own files without the sheet, only compare their digests.
- A backup with more than 5000 entries in the device log is neither made nor opened, so that a hostile file cannot keep a phone busy.
- If a phone goes out while it writes a backup, half a file can stay. It never counts and never takes the place of another one, but nobody deletes it either.
- To tell which old files are whole, the app reads its own files again after every backup. A cloud storage may have to load them for that.
- What a cloud storage does with a file after it took it, the app cannot see. It only knows that the other app gave back the same bytes.
- Merging two members cannot be undone, and the app cannot check whether they are the same person. It asks before.
- An entry that was deleted for good after a backup comes back when somebody fetches private entries from it.
- Up to a day may be missing.
