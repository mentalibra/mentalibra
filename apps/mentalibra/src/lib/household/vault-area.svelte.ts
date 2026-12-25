import { lockVaultArea, withVaultLocked } from "./vault.ts";

export const vaultAccess = $state({
  generation: 0,
  pendingLocks: 0,
  lockFailed: false,
});

export function lockVault() {
  void withVaultLocked(vaultAccess, async () => {
    try {
      await lockVaultArea();
      vaultAccess.lockFailed = false;
    } catch {
      vaultAccess.lockFailed = true;
    }
  });
}
