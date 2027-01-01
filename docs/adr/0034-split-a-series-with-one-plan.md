# 0034 – Split a series with one plan for all of its sections

- Status: accepted
- Date: 2026-12-30

## Context

"This and all following" ends a series the day before and lets another event go on. If each of the two events keeps its own end and its own cancelled days, devices that change the series at the same time spoil it: a day cancelled on one device goes to the event that has just ended on the other one, and is back in the calendar. In a model with Automerge, 344 of 3,000 random cases had days twice, and in 163 a cancelled day came back.

## Decision

- Each section of a series is an event of its own, with its own title, time and rhythm. `continues` names the first series and the day from which on the section goes on.
- The plan is kept only at the first series: `split:<day>` and `excluded:<day>`, each as a field of its own. If devices disagree about a day, the mark stays.
- A section lasts until the day before the next split. That is worked out when it is read (`SeriesSchedule`) and never saved.
- The identifier of a section and of its first block come from the first series and the day, so that two devices that split on the same day get one section.
- A changed single day always belongs to the first series, whichever section it is in.
- To delete "this and all following" is a split that nothing goes on from.
- A section that moves to the other area takes its days along and stands alone from then on. If it was the first one, the others do so too.
- After a sync, a block only ever loses days. It never gets any and never says more.

## Consequences

- The same random changes on two devices leave no day twice, none comes back, and the family sees the same days as busy. A test repeats that with the real classes.
- Apps from before this decision do not know the split and show days twice until they are updated.
- If one device moves the first section to the other area while another one splits it, the new section has no plan any more, and cancelled days can come back.
