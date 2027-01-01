# 0033 – A birthday is an ordinary event with a gift ahead of it

- Status: accepted
- Date: 2026-12-29

## Context

Birthdays should be in the calendar, with a task to think of a gift some days before. The household already knows the birthdays of the persons it cares for, and later those of contacts. Two devices can add the same person while they are apart.

## Decision

- **A birthday is an ordinary shared event** that takes a whole day and comes back every year. Only birthdays that somebody chose get in, because everybody in the household sees them.
- **The identifier of the event comes from the person.** Added on two devices, the birthday is there once. One that was typed by hand gets a drawn identifier: two people can have the same name.
- **What it was added with is one value** (`event:<id>:source`). What somebody changes later is stored in the usual fields and counts instead, so adding the same person elsewhere never undoes it. Adding it again on purpose brings back the name and the date.
- **The task for the gift is worked out from the event** on every device, like the tasks that follow others (ADR 0031). Only what somebody changes about it is stored. It goes when the event goes, and moves when the event moves. If the birthday is deleted from a day on (ADR 0034), it ends there, and adding the birthday again undoes that. If the birthday only goes on in another way from a day on, the gift stays as it was.
- **A due date can count back from its rhythm** (`lead_days`). For March 1, fourteen days before are February 15 or, in a leap year, February 16.
- **Without a year of birth the event begins in the last leap year**, so that February 29 can come back.

## Consequences

- The titles are in the language of whoever added the birthday.
- Whoever takes a birthday into their private area loses the gift with it, also after sharing it again. Adding the person once more brings it back.
- An app from before does not show birthdays, because the title is not where it looks. It damages nothing.
- A gift belongs to nobody until somebody takes it.
