/** Calls of the private interactions and the auto-lock around them. */
import { invoke } from "@tauri-apps/api/core";
import type { StoreProblem } from "./setup.ts";

export type OpenPrivateOutcome =
  | { kind: "Opened" }
  | { kind: "WrongPin" }
  | { kind: "Wait"; value: number }
  | { kind: "Unreadable"; value: StoreProblem };

/** Rejects if the attempt could not be saved. */
export const openPrivateArea = (pin: string) =>
  invoke<OpenPrivateOutcome>("open_private_area", { pin });

export const lockPrivateArea = () => invoke<void>("lock_private_area");

/** Locks after this long without input. */
export const IDLE_MILLIS = 5 * 60 * 1000;

type Timers = {
  setTimeout: (run: () => void, millis: number) => number;
  clearTimeout: (id: number) => void;
};

/**
 * Calls `lock` once nothing was typed or tapped for `idleMillis`, and at
 * once when the app is hidden. `activity` restarts the wait.
 */
export function createAutoLock(
  lock: () => void,
  timers: Timers,
  idleMillis = IDLE_MILLIS,
) {
  let timer: number | undefined;
  const restart = () => {
    if (timer !== undefined) timers.clearTimeout(timer);
    timer = timers.setTimeout(lock, idleMillis);
  };
  return {
    activity: restart,
    hidden() {
      if (timer !== undefined) timers.clearTimeout(timer);
      timer = undefined;
      lock();
    },
  };
}
