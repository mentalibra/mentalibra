import type { JoinRequestSummary } from "./pairing.ts";

/** The device that waits for a decision, if there is one. */
export const joinRequest = $state<{ waiting: JoinRequestSummary | null }>({
  waiting: null,
});
