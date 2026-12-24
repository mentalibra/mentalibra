/** Calls of the vault interactions and guards against replies after a lock. */
import { invoke } from "@tauri-apps/api/core";
import type { StoreProblem } from "./setup.ts";

export type VaultStatus = "PrivateLocked" | "NotSetUp" | "Locked" | "Open";

export type VaultInputProblem =
  | "PasswordTooShort"
  | "VaultLossNotConfirmed"
  | "PrivateAreaLocked"
  | "VaultAlreadyExists";

export type SetUpVaultOutcome =
  | { kind: "Created" }
  | { kind: "Invalid"; value: VaultInputProblem[] }
  | { kind: "SaveFailed" }
  | { kind: "Locked" };

export type OpenVaultOutcome =
  | { kind: "Opened" }
  | { kind: "WrongPassword" }
  | { kind: "Wait"; value: number }
  | { kind: "Locked" }
  | { kind: "Problem"; value: StoreProblem };

export const getVaultStatus = () => invoke<VaultStatus>("vault_status");

export const setUpVault = (password: string, lossConfirmed: boolean) =>
  invoke<SetUpVaultOutcome>("set_up_vault", { password, lossConfirmed });

export const openVault = (password: string) =>
  invoke<OpenVaultOutcome>("open_vault", { password });

export const lockVaultArea = () => invoke<void>("lock_vault");

export const VAULT_IDLE_MILLIS = 60 * 1000;

type VaultAccess = { generation: number; pendingLocks: number };

export async function withVaultLocked(
  access: VaultAccess,
  lock: () => Promise<void>,
) {
  access.generation++;
  access.pendingLocks++;
  try {
    await lock();
  } finally {
    access.pendingLocks--;
  }
}

export async function runVaultRequest<T>(
  access: VaultAccess,
  request: () => Promise<T>,
  accept: (reply: T) => void,
) {
  if (access.pendingLocks > 0) return;
  const generation = access.generation;
  const reply = await request();
  if (generation === access.generation) accept(reply);
}
