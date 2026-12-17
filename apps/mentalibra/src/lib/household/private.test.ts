import { describe, expect, it } from "vitest";
import { createAutoLock, IDLE_MILLIS } from "./private";

function fakeTimers() {
  let now = 0;
  let next = 1;
  const pending = new Map<number, { at: number; run: () => void }>();
  return {
    timers: {
      setTimeout: (run: () => void, millis: number) => {
        pending.set(next, { at: now + millis, run });
        return next++;
      },
      clearTimeout: (id: number) => void pending.delete(id),
    },
    advance(millis: number) {
      now += millis;
      for (const [id, { at, run }] of [...pending]) {
        if (at <= now) {
          pending.delete(id);
          run();
        }
      }
    },
  };
}

describe("createAutoLock", () => {
  it("locks after five idle minutes", () => {
    const clock = fakeTimers();
    let locks = 0;
    const autoLock = createAutoLock(() => locks++, clock.timers);
    autoLock.activity();
    clock.advance(IDLE_MILLIS - 1);
    expect(locks).toBe(0);
    clock.advance(1);
    expect(locks).toBe(1);
  });

  it("waits again after every input", () => {
    const clock = fakeTimers();
    let locks = 0;
    const autoLock = createAutoLock(() => locks++, clock.timers);
    autoLock.activity();
    clock.advance(IDLE_MILLIS - 1000);
    autoLock.activity();
    clock.advance(IDLE_MILLIS - 1000);
    expect(locks).toBe(0);
    clock.advance(1000);
    expect(locks).toBe(1);
  });

  it("locks at once when the app is hidden, and only once", () => {
    const clock = fakeTimers();
    let locks = 0;
    const autoLock = createAutoLock(() => locks++, clock.timers);
    autoLock.activity();
    autoLock.hidden();
    expect(locks).toBe(1);
    clock.advance(IDLE_MILLIS);
    expect(locks).toBe(1);
  });
});
