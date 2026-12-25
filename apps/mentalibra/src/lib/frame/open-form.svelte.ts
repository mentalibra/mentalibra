import type { Leaving, OpenForm } from "./leaving.ts";

/** What stands in the way of leaving the open page. */
export const leaving = $state<Leaving>({ form: null, asked: false });

/** Not a state: while an effect is cleaned up, a state shows its old value. */
let latest: OpenForm | null = null;

/** Puts a form in the way. The answer takes it away, but no later one. */
export function standInTheWay(form: OpenForm): () => void {
  latest = form;
  leaving.form = form;
  leaving.asked = false;
  return () => {
    if (latest !== form) return;
    leaving.form = null;
    leaving.asked = false;
  };
}
