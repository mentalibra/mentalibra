# 0020 – Every entry has a key of its own at the root of its area

- Status: accepted
- Date: 2026-12-25

## Context

Tasks, cared-for persons and later events and lists live in the Automerge document of an area. Devices are offline for days and create entries at the same time. If two devices both create a collection under the same key, for example `tasks`, Automerge keeps only one of the two maps, and everything in the other one is gone. Creating all collections when a household is founded does not help: households that exist already have none, and every new kind of entry would bring the problem back.

Tasks also come back. If completing a task created the next one, two devices completing it at the same time would create two.

## Decision

- Every entry has a key of its own at the root of the document: `task:<id>`, `person:<id>`. There are no collections of entries.
- A map inside an entry, such as `persons` or `completions`, is created together with the entry.
- Writing touches only the values that differ. A value that this app cannot read stays as it is until somebody sets a new one.
- Values that only make sense together, such as day, time and rhythm of a due date, are replaced as a whole. If anything in it is unknown, the task is shown without a date.
- Private or shared follows from the area a task is in, not from a field. Which private area is the own one says the keyring, never the family document.
- An entry that changes its area is written to the new one first and then removed from the old one. The private area says which copy replaces which, because no other member can change it. Any own device can finish such a move. If the private area has the entry, that copy counts until then.
- A private copy goes only once the family really sees the one that replaces it, with a title that can be read. What another member shares under the same key afterwards is an entry of their own: it stays, and the private copy hides it only on the own devices.
- An area keeps everything that ever was in it. So the family area only ever gets what the person saw and confirmed: not what the entry was before, and nothing this app does not know.
- A device only records **that** an occurrence of a task was done, under `<number>:<device>`, with the date it had. Which one is next is calculated from that. The next occurrence is never stored.
- The occurrence with the highest number that was done counts, even if earlier ones are missing. Without this rule, undoing one device's completion would hide what another device did after it.
- Events and busy blocks have no map of their own. Each field is a value at the root: `event:<id>:title`. So several devices can create the same event at the same time, which calendar synchronization will do, and what one deleted can come back. Title, place, time, excluded days and trash are JSON texts, so that a newer app can note next to the value what it was based on. Time and rhythm are one value.
- An event that only says "busy" is in the private area. A **busy block** in the family area stands for it, with an identifier of its own, the member and the time. Only the event knows its block, and whether it has one is a decision of its own there: if two own devices decide differently at the same time, the event is private and the block goes. A new time repeats that decision, so a time typed as private never meets a block that somebody else allowed. A single event becomes a point in time without its time zone; a rhythm needs the time zone, or it would be off by an hour after a clock change. The rule of another calendar never gets into a block, only its first time.
- A busy block has a **label** only if the person chose a reason for that event (#92): a category or the title. The reason is kept at the event, the label at the block. If two own devices choose differently at the same time, neither counts and the others see only "busy". So a choice that tells nothing is written down and never just removed: a removal would lose against a title written elsewhere. A category this app does not know shows as "busy", and a title of another device is cut off after 200 characters. A title that was shown once stays in the history of the family area.
- The private event is saved before its block. The private area notes every block an event ever had, so a block that arrives late or lost against another one is removed. A missing block is never added on its own: a device with an old private area would bring old times back. The next time the event is saved brings it.

## Alternatives

- **Fixed document parts from the start** (an initial change that every device shares). Works only for kinds known at the start.
- **One document for each entry.** Every one would need its own key, file and sync.

## Consequences

- Listing one kind of entry reads all keys of the document, or all keys of its kind for events.
- Every step of a move is a finished change of its own. Otherwise a device that got the first one in between could not take the next.
- Two devices that complete the same occurrence come to the same next one in whatever order they sync.
- While both areas of a moved entry are on their way to another own device, the entry may be missing there for a moment.
- What others change about an entry while somebody makes it private is lost, and what another own device changes about it while it is on its way to the family.
- If another member deletes the old copy of an event while it is shared again, the new one can end up in the trash. The private copy stays then, unless it was tidied up already.
- If two own devices share an event at the same time and one of them stops while making it private again, the family may see either of the two, or fields of both.
- Sharing an entry replaces whatever the family has under the same key by then.
- Trying a move again changes nothing about an entry that has arrived. If what the form asked for is not there any more, the page says so.
- Of several private copies made at the same time on own devices, only the one that shows is kept when the entry is shared or tidied up.
- What is left of an event in the private area after it was shared are the identifiers of its blocks. They are never cleaned up.
- The others see how many busy blocks there are and how long they last, and in the history that a block was moved. When a shared event becomes a busy block or the other way round, the history also shows which block it was: both change at the same moment, and the others knew or know the event anyway.
- A shared event also says when it was created, even if it was private then.
- Completions are not cleaned up. A daily task gathers about 365 a year.

## Addition: single days of a series (#149)

- A day that is cancelled is a value of its own at the series, `excluded:<day>`. A day that is different is an event of its own, and the series leaves the day out. So the calendar, reminders and busy blocks need no special case.
- The identifier of that event, and of its first block, is calculated from the series and the day. Two devices that change the same day make one event, merged field by field like any other.
- A day that one device brings back while another one leaves it out stays left out: the other one may have put an event there, and the day must not show twice.
- Both changes are in the same area and saved in one step. That is why a single day cannot be shown to others than the series at the same moment. Afterwards it is an event like any other.
- An event that names its series loses that name when it is moved into the family area. Whoever knows the identifier of a private series could tell which blocks belong to it.
- Deleting or moving the whole series leaves the changed days where they are.
