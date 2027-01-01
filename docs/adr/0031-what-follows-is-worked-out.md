# 0031 – What follows from a task is worked out, not stored

- Status: accepted
- Date: 2026-12-29

## Context

Many things have a next step that somebody has to remember: a classified ad has to be extended, the price lowered, the bike taken off the list once it is sold. Mentalibra should bring these tasks by itself. But two devices can do the same task while they are apart, somebody can undo it, and somebody else may already have changed the next one.

## Decision

- **What follows is written on the task, and copied into every completion.** Only the copy counts. Whoever changes the form later changes nothing about what was already done.
- **The next tasks are worked out from the completions**, on every device alike. Their identifiers come from the task before, the occurrence and the step. Two devices that did the same therefore get one next task, not two.
- **Only what somebody changes about such a task is stored**, each part on its own at the root of the document. Undoing the task before takes the next one away. Doing it again brings it back with its changes.
- **An end is worked out, too.** Doing a task can end its own rhythm or that of all tasks that began with it. Undoing it takes the end back, even if somebody moved the next date in the meantime. “All tasks that began with it” are those from the same occurrence, not what followed from them in turn.
- **A changed step gets a new identifier**, so that changes to the old next task never land on another one.
- **At most five steps, and two times in a row.** What another device writes has to pass the same rules, otherwise nothing follows from it.
- **A next task stays where the task before is**, private or shared. If the task before moves, what already followed stays behind and goes on by itself.
- **The first write of a step raises the version of the area** (ADR 0028). An older app would do the task without anything following.

## Consequences

- To make a next task private, the task before has to be private when it is done.
- Repeated tasks of this kind come back every so many days, not on certain weekdays. Whoever wants that edits the next task.
- If one device moves the task while another one completes it, that completion and what follows from it are lost, like any other change to a task that is moved away.
- Many completions make many next tasks. The effort grows with what was really done, and nobody can build a circle, because the identifiers are hashes.
