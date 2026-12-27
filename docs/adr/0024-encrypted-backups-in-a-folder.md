# 0024 – Encrypted backups in a folder of the household's choice

- Status: accepted
- Date: 2026-12-27

## Context

The devices of a household are each other's copies, and the recovery sheet lets a new device in as long as one of them still works. If all of them are lost at once, everything is gone. There is no server that could keep a copy, and none is wanted.

## Decision

- **One file per backup, in a folder that somebody chooses on the device.** Any folder will do: one that a cloud storage copies, a network drive or a USB stick. So far only the app for Windows can write to one.
- **The recovery sheet opens it, nothing else.** Every file gets a fresh key, wrapped for the public part of the sheet. Making a backup therefore needs neither the code nor the PIN and also works while the app is locked. Without a sheet that could open it, there is no backup.
- **The file shows where it comes from.** The device that made it signs it, and the file holds the device log of that moment. When a sheet is made, the app seals the identity of the household with the code of the sheet. The device that replaced the sheet signs the seal, and a sheet counts only once its seal is saved. A file is only accepted if the seal fits, so nobody without the sheet can pass off an invented household.
- **Only what opens again counts as a backup.** Before writing, the app makes every check of opening that needs no code.
- **Files are never overwritten.** A new file is written under another name, read back and compared before it counts. Every device deletes only its own old files, never the last three that are whole. It remembers a digest of every file it wrote, so a file that was damaged later takes the place of no other one. After a new sheet, the newest file for the former one stays for 30 days.
- **Once a day if something has changed, otherwise once a week.** Every device that makes backups notes the day in the family area, so that "Today" can mention it if none is known for two weeks.
- **Restoring founds a new household** with new keys and a new device log, filled with the former content. Background jobs start again, without what former devices had reserved. The entries keep their identifiers. Only the identifier of the person who restores changes, because it follows from the device key (ADR 0017), and every reference to it is rewritten. Lost devices do not belong to the new household. Everybody else joins again with an invitation.
- **The format has a number**, and the test `earlier_backup` restores files of earlier versions. The release pipeline runs it.

## Consequences

- Whoever holds the file and its sheet reads everything in it. A new sheet protects only new backups. The app says so.
- The provider of the folder sees when a backup was made, how large it is and which files belong to the same device. The beginning of every file is readable: the identifier and the salt of the recovery sheet, both random. They show which files belong to the same sheet, and so to the same household, but not which one that is. The provider can hold back the newest file, but not read or forge one.
- Somebody who once belonged to the household can still make a file with a device from back then. The preview names the device and the person, and warns if the household had not agreed whether that device still belongs to it. Whether a device was removed later, or whether there is a newer backup, a single file cannot know. The preview says so.
- Private entries and the vault are not in the backup yet. The app says so.
- Recovery sheets of earlier versions have no seal. Such a household needs a new sheet before its first backup.
- A backup does not undo anything in a household that still exists, and a household on the device is never replaced.
- A damaged old file never counts as a whole one, but the app does not report it. It cannot open its own files without the sheet, only compare their digests.
- A backup with more than 5000 entries in the device log is neither made nor opened, so that a hostile file cannot keep a phone busy.
- Up to a day may be missing.
