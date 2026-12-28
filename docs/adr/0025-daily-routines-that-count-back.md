# 0025 – Daily routines that count back from their goal

- Status: proposed
- Date: 2026-12-28

## Context

An evening with children has a goal, such as "in bed at eight", and several steps before it. What families need is not a list to tick off but the moment when they have to begin. Several devices may change the same routine without knowing of each other.

## Decision

- **Start times are calculated, never stored.** A routine has a goal, steps with their minutes and the days it takes place. Whoever changes one step moves everything before it.
- **Real time counts, not the clock face.** On a night when the clocks change, the durations stay right and the goal keeps its time on the wall. A routine keeps the time zone it was created in.
- **The steps are one value.** Order and durations only make sense together. If two people change them at the same time, one version counts as a whole. The page shows both until somebody chooses.
- **A break is an ordinary step** with a mark, so that it has its place in the plan.
- **Everything else about a routine is a field of its own** in the family area, under `routine:<id>`. Routines are never private.
- **A nudge comes before the first step**, for everybody who carries the routine out. The quiet hours do not hold it back, because the household chose the time itself. It has a notification channel of its own that vibrates without a sound. It expires a quarter of an hour after the first step should have begun.

## Consequences

- Earlier versions of the app keep the routines of others in the document but neither show them nor remind of them.
- A routine that cannot be read is shown as such and can only be deleted. Its data stays as it is.
- Whoever goes back to an earlier version of the app loses the record of what this device has already shown, because it does not know the nudge. The record begins anew.
- Whether a routine was carried out is not known yet. The nudge therefore also comes if somebody has begun early.
