# 0032 – A question with different answers waits for somebody

- Status: accepted
- Date: 2026-12-29

## Context

Sometimes the next step depends on an answer: “Is it sold?” ends a classified ad, “Do the shoes still fit?” leads to buying new ones in the right size. Two people can answer the same question differently while their devices are apart. Usually the later change wins, but a clock that is wrong would then decide what is bought.

## Decision

- **A task can ask for yes or no, or whether a size still fits.** It is answered instead of ticked off. The steps after each answer follow ADR 0031.
- **The answer is part of the completion**, together with the steps that were shown for it. If the question has changed since it was shown, the answer is not taken.
- **Different answers count for nothing until somebody chooses one.** No task follows, no size is kept and nothing ends. The same answer after different steps differs, too. Until then it is not listed as done either.
- **Choosing takes one of the given answers with its own steps**, never a mix. It replaces what all the devices that were shown had answered. A different answer nobody saw while choosing opens the question again. The page names exactly the answers it showed, so nobody chooses one that was given anew in the meantime.
- **An answer counts more than a tick without one** for the same occurrence. The tick may come from a device that did not know of the question yet.
- **A new size is read from the answer**, not stored a second time. Undoing the answer takes the size back. Such a size cannot be removed on its own.
- **The answer is part of the identifier of the next task.** Changes to a task that followed from “31” never land on the one that follows from “32”.
- **A private task cannot ask for a size**, because everybody can see sizes.
- **A question that this version cannot read** is shown as such and cannot be ticked off.

## Consequences

- Until somebody chooses, the task stays in the lists, even if a later occurrence is already due.
- When a private task is shared, its earlier answers and their steps stay behind.
- Sizes from a task in the trash still count, until it is gone for good. They are gone, too, once the task is moved to the private area.
- The chosen answer keeps the day that counted before, so that the rhythm does not move. A size can therefore be dated a few days later than it was measured.
- If a person is put in place of a former one (ADR 0024) while another device chooses, the replaced answers can come back. The question is then open again, and somebody chooses once more.
