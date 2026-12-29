# 0029 – Single tasks are offered, too

- Status: accepted
- Date: 2026-12-29

## Context

Until now, giving a task to somebody else put it on their list at once. That is how delegating turns into pushing work around. Responsibilities are already offered (ADR 0028). Single tasks change hands far more often, and helping out must stay a single tap.

## Decision

**Who is asked**

- **Whoever should take on a task is asked first**, also when it is created for them. Until they agree, it stays with whoever has it, or with nobody.
- **Taking a single occurrence off somebody needs no answer.** That is help. Taking a task over for good does need one.
- **An offer names the occurrence, the scope and the assignment it was made for.** Once any of them has changed, it has no effect.
- **Several offers can be written at the same time.** They are all kept, and the first one that waits counts, on every device the same.
- **Closed stays closed.** Whatever was declined, taken back or replaced leaves a mark at the root of the document that is never deleted. A device that was away for long cannot bring the offer back.
- **The first offer raises the version of the area**, as the first responsibility does. An older app would give the task away without asking.

**How somebody hears of it**

- **Every open question is in the next morning overview.** Nothing rings by itself.
- **A question that cannot wait arrives on its own as soon as the phone can be reached.** The quiet hours still win.
- **Each device keeps when it first saw an offer**, in the file of its reminders (format 3; 1 and 2 are still read). The time the offer names comes from another clock and is only shown.

**Notes with links**

- **A task carries what is known already**, up to 4,000 characters.
- **Links open in the browser, never in the app.** Only `http` and `https` are links. The page first shows the host and the whole address, because the text around a link can pretend anything. The plugin that opens them accepts nothing else either.

## Consequences

- A household with an offer needs the current app on every device.
- A new task for somebody else is open until they agree, and the page of today says so.
- A refusal is not announced. Whoever asked sees it on the page of today.
- `tauri-plugin-opener` is a new dependency on both platforms.
