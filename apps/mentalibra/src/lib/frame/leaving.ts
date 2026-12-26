/** Asks once before typed input is lost. */

/** A form that is open on the page right now. */
export type OpenForm = { hasChanges: () => boolean; close: () => void };

export type Leaving = {
  form: OpenForm | null;
  /** The form asks whether to discard the input. */
  asked: boolean;
};

/** Whether the page may change now. If not, the open form asks. */
export function mayLeave(leaving: Leaving): boolean {
  if (leaving.form?.hasChanges() && !leaving.asked) {
    leaving.asked = true;
    return false;
  }
  leaving.form = null;
  leaving.asked = false;
  return true;
}

/** Whether nothing typed is lost if the page changes without a question. */
export const hasNothingToLose = (leaving: Leaving): boolean =>
  !leaving.form?.hasChanges();

/** Whether "back" may change the page now. It closes an open form first. */
export function mayGoBack(leaving: Leaving): boolean {
  const form = leaving.form;
  if (mayLeave(leaving)) form?.close();
  return form === null;
}
