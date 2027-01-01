# 0030 – Asking again stays private

- Status: accepted
- Date: 2026-12-29

## Context

Tasks that nobody gets round to are the moment when one parent begins to check up on the other. Mentalibra should take over the asking, but it must never tell on anybody: that a task is overdue at somebody's place is not news for the family. What others learn is only what the person themselves asks for, or agreed to beforehand.

## Decision

**Three steps, each after the period of the responsibility (3 days unless somebody changes it). Tasks without a responsibility are not asked about**

1. Whoever does the task is **reminded once more**.
2. They are asked whether **somebody should relieve them**. The question stays on their page of today until they answer.
3. If they did not react, Mentalibra asks **one person they have chosen beforehand** whether that person takes the task on this time.

**What is stored and where**

- **The steps are computed, never stored.** They follow from the due day, the period and the current time, so every device comes to the same result.
- **"Later" and the choice of a person live in the background area** of ADR 0022, which only the person's own devices can read. The family area gets no trace of either.
- **A pause never becomes shorter.** If two own devices put a task off at the same time, the longer pause counts.
- **If two own devices chose different persons at the same time, nobody is asked** until one is chosen again. The choice in the family area is ignored: another member cannot agree to anything in my name.

**One question, not several**

- **The third step is an ordinary offer** (ADR 0029). Its id is derived from the key of the background area, the task and its occurrence. Several own devices therefore write the same offer, and nobody else can work out that id beforehand.
- **An offer that was once closed is never made again by itself.** Taking it back also puts the task off until the next day.
- **The check runs in the background after each sync**, because only then does a device know what was put off elsewhere. Only an active device of the person asks.

**Whoever asked learns when an answer is missing**, once the period has passed again. Whoever was asked hears of the question one more time, and then no more.

## Consequences

- A device without the background area neither puts off nor asks anybody. The page says so.
- Whoever chooses a person while many tasks are long overdue sends one question for each of them.
- If two own devices have not reached each other for days and different persons were chosen there, both can be asked. The same goes for a task that was put off or done on a device out of reach.
- The refusal of a device whose clock is more than a day ahead does not count as a new beginning.
- The person I chose stays chosen if they come back under a new identifier (ADR 0024).
- "Later" and the chosen person are not part of a backup. After a restore they have to be chosen again.
- An offer from the third step looks like one the person has written. That is what they agreed to when they chose somebody.
