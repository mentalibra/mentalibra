# 0028 – Responsibilities that are offered, not assigned

- Status: accepted
- Date: 2026-12-29

## Context

Much of the mental load is not the task but remembering it. A household wants to say who takes care of a topic for good, such as shoes or the car, and to hand it over without anybody being pushed into it. Several devices change this at the same time, often without a connection between them.

## Decision

**What a responsibility is**

- **Remembering and doing are two parts.** Each belongs to a member, or to nobody. Mentalibra can remember, but it does nothing itself.
- **It is always shared.** Sharing out work only happens in the open.
- **A task follows its responsibility.** Who takes care of it is calculated whenever it is shown and never copied, so handing over is a single write. Somebody else can still take on one occurrence.

**Handing over**

- **Whoever else has a say is asked first.** Only what concerns nobody else happens at once. Until there is an answer, everything stays as it is.
- **An offer belongs to one assignment.** Both owners are one value with a drawn identifier, and an offer names the one it was made for. After any change it has no effect, even if the parts come back to the same person. Clocks play no role.
- **A refusal is kept apart from the offer**, so that it cannot replace a newer one.
- **If two devices assign at the same time, one of the two counts as a whole**, and the page says so.
- **This is an agreement, not a lock.** A changed app of a member could write any owner, as it could change any shared task.

**A new version of the family area**

- **The area goes from version 0 to 1 with the first responsibility**, in the same change. Until then, older apps take part as before. After that they accept nothing and ask for the update. The page says so before the first entry.
- **The version only ever rises.** Devices that raise it at the same time write the same value.
- **Tasks have new fields for who takes care of them.** As soon as one of them is there, the old ones do not count any more, so an older app cannot reassign a task that follows a responsibility.

## Consequences

- There is no way back to version 0 for a household with a responsibility.
- An offer reaches the other person with the next sync. They see it on the page of today. It does not notify them yet.
- A member whose devices are all suspended cannot be asked, and nobody can take over what they have until a device of theirs takes part again.
- Titles and texts of any length are read, but cut off at 20,000 characters. The number of entries has no limit, as anywhere else in the family area.
