import { lockPrivateArea } from "./private.ts";

/**
 * Whether the private area is open. The app PIN opens it together with the
 * household, so unlocking and founding set it.
 */
export const privateArea = $state({ open: false });

export function lockPrivate() {
  if (!privateArea.open) return;
  privateArea.open = false;
  void lockPrivateArea();
}
