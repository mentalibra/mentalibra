# 0027 – A week plan that can be printed

- Status: proposed
- Date: 2026-12-29

## Context

Children who cannot read yet want to know what happens today, and adults want to see the whole week. Everything needed for that is in the daily routines and in the calendar already. The sheet hangs on the fridge, where every visitor can read it.

## Decision

- **The plan is worked out, never stored.** Only the picture of an event or of a routine is stored.
- **Nothing private gets into it**, not even that somebody is busy, no matter whether the private area is open. An event that becomes private loses its picture, because that would still tell something about it.
- **The usual week is the default.** It has routines and what comes back every few weeks and has begun by now. Single events are there only for a chosen week.
- **The page reads the plan again right before it prints.** If something has changed, it shows that first and prints after another tap.
- **One page of A4 in landscape.** The size of the boxes follows from how many there are. If even the smallest do not fit, the sheet says how many are left out.
- **The pictures come from OpenMoji** (CC BY-SA 4.0) and are part of the app. They have black outlines and work without colour. Their names are stored, so a picture is never renamed or taken away. An app that does not know a name shows no picture.
- **Android prints through its own print service.** A page in a web view cannot open the print dialog there, so the app does. That also saves PDF files and needs no service of Google. Everywhere else, the page asks its browser.

## Consequences

- The picture of an event has a place of its own in the family area, outside the event. A subscribed calendar that loses an event for a while does not lose the picture.
- Whoever changes a picture changes it for everybody.
- The pictures keep their own license. The page names the source.
