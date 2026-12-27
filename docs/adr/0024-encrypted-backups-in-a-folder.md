# 0024 – Encrypted backups in a folder of the household's choice

- Status: accepted
- Date: 2026-12-27

## Context

The devices of a household are each other's copies, and the recovery sheet lets a new device in as long as one of them still works. If all of them are lost at once, everything is gone. There is no server that could keep a copy, and none is wanted.

## Decision

- **One file per backup, in a folder that somebody chooses on the device.** Any folder will do: one that a cloud storage copies, a network drive or a USB stick. So far only the app for Windows can write to one.
- **The recovery sheet opens it, nothing else.** Every file gets a fresh key, wrapped for the public part of the sheet. Making a backup therefore needs neither the code nor the PIN and also works while the app is locked. Without a sheet that could open it, there is no backup.
- **The file shows where it comes from.** The device that made it signs it, and the file holds the device log of that moment. When a sheet is made, the app seals the identity of the household with the code of the sheet. A file is only accepted if this seal fits, so nobody without the sheet can pass off an invented household.
- **Files are never overwritten.** A new file is written under another name, read back and compared before it counts. Every device deletes only its own old files, never the last three. After a new sheet, the newest file for the old one stays for 30 days.
- **Once a day if something has changed, otherwise once a week.** Every device that makes backups notes the day in the family area, so that "Today" can mention it if none is known for two weeks.
- **Restoring founds a new household** with new keys and a new device log, filled with the former content. The entries keep their identifiers. Only the identifier of the person who restores changes, because it follows from the device key (ADR 0017), and every reference to it is rewritten. Lost devices do not belong to the new household. Everybody else joins again with an invitation.
- **The format has a number**, and the test `earlier_backup` restores files of earlier versions. The release pipeline runs it.

## Consequences

- Whoever holds the file and its sheet reads everything in it. A new sheet protects only new backups. The app says so.
- The provider of the folder sees when a backup was made and how large it is. It can hold back the newest file, but not read or forge one.
- Somebody who once belonged to the household can still make a file with a device from back then. The preview names the device and the person. Whether a device was removed later, a single file cannot know.
- Private entries and the vault are not in the backup yet. The app says so.
- Recovery sheets of earlier versions have no seal. Such a household needs a new sheet before its first backup.
- A backup does not undo anything in a household that still exists, and a household on the device is never replaced.
- Up to a day may be missing.
