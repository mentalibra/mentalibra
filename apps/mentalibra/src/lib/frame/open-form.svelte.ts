import type { Leaving } from "./leaving.ts";

/** What stands in the way of leaving the open page. */
export const leaving = $state<Leaving>({ form: null, asked: false });
