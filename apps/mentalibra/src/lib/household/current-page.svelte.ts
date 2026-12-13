import type { Page } from "./setup.ts";

/** Outlives navigation, so coming back does not ask for the PIN again. */
export const current = $state<{ page: Page }>({ page: { name: "starting" } });
