import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createAutoLock } from "./private.ts";
import {
  getVaultStatus,
  lockVaultArea,
  openVault,
  runVaultRequest,
  setUpVault,
  VAULT_IDLE_MILLIS,
  withVaultLocked,
} from "./vault.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((settle) => (resolve = settle));
  return { promise, resolve };
}

describe("vault commands", () => {
  beforeEach(() => vi.mocked(invoke).mockClear());

  it("passes the exact password and explicit loss confirmation", async () => {
    await setUpVault("  sample vault password ", true);
    await openVault("  sample vault password ");
    await getVaultStatus();
    await lockVaultArea();
    expect(vi.mocked(invoke).mock.calls).toEqual([
      [
        "set_up_vault",
        { password: "  sample vault password ", lossConfirmed: true },
      ],
      ["open_vault", { password: "  sample vault password " }],
      ["vault_status"],
      ["lock_vault"],
    ]);
  });
});

describe("vault locking", () => {
  it.each(["button", "background", "idle", "private area"] as const)(
    "discards a late successful reply after a %s lock",
    async (trigger) => {
      vi.useFakeTimers();
      try {
        const access = { generation: 0, pendingLocks: 0 };
        const reply = deferred<string>();
        const accept = vi.fn();
        const started = runVaultRequest(access, () => reply.promise, accept);
        const command = vi.fn(async () => {});
        const lock = () => void withVaultLocked(access, command);
        const timers = {
          setTimeout: windowlessSetTimeout,
          clearTimeout,
        };
        const autoLock = createAutoLock(lock, timers, VAULT_IDLE_MILLIS);
        autoLock.activity();
        if (trigger === "background") {
          autoLock.hidden();
        } else if (trigger === "idle") {
          await vi.advanceTimersByTimeAsync(59_999);
          expect(command).not.toHaveBeenCalled();
          await vi.advanceTimersByTimeAsync(1);
        } else {
          lock();
        }
        expect(command).toHaveBeenCalledTimes(1);
        reply.resolve("Opened");
        await started;
        expect(accept).not.toHaveBeenCalled();
        await runVaultRequest(access, async () => "Opened", accept);
        expect(accept).toHaveBeenCalledWith("Opened");
      } finally {
        vi.useRealTimers();
      }
    },
  );

  it("waits for all outstanding lock commands before accepting new requests", async () => {
    const access = { generation: 0, pendingLocks: 0 };
    const first = deferred<void>();
    const second = deferred<void>();
    const locking = withVaultLocked(access, () => first.promise);
    const lockingAgain = withVaultLocked(access, () => second.promise);
    const request = vi.fn(async () => "Open");
    second.resolve();
    await lockingAgain;
    const accept = vi.fn();
    await runVaultRequest(access, request, accept);
    expect(request).not.toHaveBeenCalled();
    first.resolve();
    await locking;
    await runVaultRequest(access, request, accept);
    expect(accept).toHaveBeenCalledWith("Open");
  });
});

function windowlessSetTimeout(run: () => void, millis: number) {
  return Number(setTimeout(run, millis));
}
