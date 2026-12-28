# 0023 – Devices compare a number when pairing

- Status: accepted
- Date: 2026-12-27

## Context

An invitation is a code that a new device types or scans. The person at the inviting device then confirms the new one by its name. A name says little: the person should be sure that the device asking is the one in front of them, and the new device that it joins the household it was invited to.

There is no server that could vouch for either side, and the solution has to work without a camera, over the phone and on old phones.

## Decision

- The new device shows a **six-digit number**. The person types it on the inviting device, which never shows the number it expects. Typing cannot be skipped the way a "yes, they match" button can.
- The number covers the offer (household, inviting device, own device or new person), both public keys and the name of the new device, and a random share of each device.
- **Commit before reveal:** the inviting device first sends a hash of its share. It reveals the share only when it holds the request with the share of the new device. So neither side, nor anybody in between, can choose a share that leads to a wanted number.
- **One invitation, one request.** The invitation belongs to the first valid request for good, even if its connection breaks. Every further request would be another try to hit the number. Six digits leave a chance of one in a million per invitation.
- A person may mistype twice; the third wrong number ends the invitation. The number does not change in between.
- The new device asks whether the other one accepted the number. The core, not the page, enforces the answer: without it, nothing is saved.
- After ten minutes neither a number nor a PIN is asked for, and shortly after the connection ends, too. Nobody waits for an answer that cannot come.
- Every answer names the attempt it belongs to, on both sides. A page shows success only for the request that was just accepted.
- The device enters the signed log last, after everything else is saved. A device that was turned away is never in the household.
- The pairing protocol becomes `mentalibra/pairing/3`.
- The recovery sheet stays as it is. There are no two people who could compare, and its code is never shown on a screen as an image to scan.

## Consequences

- Both devices need this version of the app to pair. Existing households and stored data do not change.
- If a request is refused because the invitation is taken, a new code is needed.
- A person who types a number that somebody else sent them still lets that device in. The page says so.
