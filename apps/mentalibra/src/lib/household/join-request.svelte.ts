import type { JoinRequestSummary } from "./pairing.ts";

export const joinRequest = $state<{
  /** The device that waits for a decision, if there is one. */
  waiting: JoinRequestSummary | null;
  /** The invitation opened last here. Later ones have higher numbers. */
  invitationId: number;
}>({
  waiting: null,
  invitationId: 0,
});
