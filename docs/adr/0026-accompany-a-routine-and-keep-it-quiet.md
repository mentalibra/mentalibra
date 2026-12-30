# 0026 – Accompany a routine and keep it quiet

- Status: accepted
- Date: 2026-12-28

## Context

Once a routine runs, two adults with two phones want to see how far it is, often without a connection between them. Meanwhile, other reminders disturb. But a reminder that is swallowed is worse than one that disturbs, and nobody would notice it.

## Decision

**What happened on one day**

- **Every tap is a value of its own** at the root of the family area, under `run:<routine>:<day>`. Two devices never write the same object, so nothing is lost when they meet again.
- **The first tap keeps the plan of that day.** Changing the routine meanwhile does not move a run that has begun.
- **Which step counts follows from the taps alone, never from a clock.** The last step of the plan that began is the current one. A clock that is far off only costs the time of that tap: the planned time takes its place.
- **More time is stored as a total** and the longest one counts. If two people tap "30 more minutes", they mean the same 30.
- **"Finished" counts** unless somebody went on in the same plan.
- Who tapped is not stored.

**What waits meanwhile**

- **Every reminder decides for itself**, whatever else is due. Tasks and events wait for the end of a routine I carry out. They come through if they would slip into the quiet hours, and events also if they begin before.
- **There is always an end.** A routine holds back until its expected end, at most two hours after its goal, and no reminder for more than four hours in all, also if one routine takes the place of another. Without any tap it ends as planned.
- **The device remembers what waits**, since when and until when, before it sets the alarm. So nothing else that is shown meanwhile makes it count as old. If it hears later that the routine was over long ago, the reminder comes at once instead of counting as old.
- **The morning summary only takes care of what does not wait.** What is still to come and finds no room in it reminds at its own time.

## Consequences

- The file with the reminders of this device has format 2. Format 1 is still read. An earlier app cannot read format 2 and begins anew, so a reminder may come twice.
- A device that has not heard of a tap follows the plan. It may let go too early or say that a break is over although somebody has extended it. That is the price for working without a connection.
- Whoever belongs to the household can keep the reminders of the others quiet by adding routine after routine. Everybody sees these routines, and the same person could delete the tasks as well. Events that begin meanwhile come through in any case.
- On the night the clocks change, a reminder close to the edge of the quiet hours can come in them or a little late.
- An alarm that the phone delays can announce an event up to a quarter of an hour after its beginning.
- Offers and follow-ups will need rules of their own as soon as they exist.
