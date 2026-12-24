<script lang="ts">
  import { onDestroy } from "svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import { privateArea } from "./private-area.svelte.ts";
  import type { HouseholdSummary } from "./setup.ts";
  import { lockVault, vaultAccess } from "./vault-area.svelte.ts";
  import {
    getVaultStatus,
    openVault,
    runVaultRequest,
    setUpVault,
    type OpenVaultOutcome,
    type SetUpVaultOutcome,
    type VaultInputProblem,
    type VaultStatus,
  } from "./vault.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  const messages: Record<VaultInputProblem, MessageKey> = {
    PasswordTooShort: "vaultPasswordTooShort",
    VaultLossNotConfirmed: "vaultConfirmLoss",
    PrivateAreaLocked: "vaultPrivateLocked",
    VaultAlreadyExists: "vaultAlreadyExists",
  };
  let status = $state<VaultStatus | null>(null);
  let password = $state("");
  let lossConfirmed = $state(false);
  let problems = $state<string[]>([]);
  let busy = $state(false);
  let active = true;
  onDestroy(() => (active = false));

  function readStatus() {
    return runVaultRequest(
      vaultAccess,
      () => getVaultStatus().catch(() => null),
      (reply) => {
        if (!active) return;
        status = reply;
        if (reply === null) problems = [t(locale, "vaultReadFailed")];
      },
    );
  }

  $effect(() => {
    password = "";
    lossConfirmed = false;
    problems = [];
    if (!privateArea.open) {
      status = "PrivateLocked";
    } else {
      status = null;
      if (!vaultAccess.lockFailed && vaultAccess.pendingLocks === 0) {
        void readStatus();
      }
    }
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || (status !== "Locked" && status !== "NotSetUp")) return;
    busy = true;
    problems = [];
    const entered = password;
    password = "";
    const settingUp = status === "NotSetUp";
    try {
      await runVaultRequest<OpenVaultOutcome | SetUpVaultOutcome | null>(
        vaultAccess,
        () =>
          (settingUp
            ? setUpVault(entered, lossConfirmed)
            : openVault(entered)
          ).catch(() => null),
        (reply) => {
          if (!active) return;
          switch (reply?.kind) {
            case "Created":
            case "Opened":
              status = "Open";
              lossConfirmed = false;
              break;
            case "Invalid":
              problems = reply.value.map((problem) =>
                t(locale, messages[problem]),
              );
              if (
                reply.value.includes("VaultAlreadyExists") ||
                reply.value.includes("PrivateAreaLocked")
              ) {
                void readStatus();
              }
              break;
            case "WrongPassword":
              problems = [t(locale, "vaultWrongPassword")];
              break;
            case "Wait":
              problems = [
                t(locale, "waitSeconds").replace(
                  "{seconds}",
                  String(reply.value),
                ),
              ];
              break;
            case "Locked":
              void readStatus();
              break;
            case "Problem":
              current.page = { name: "storageProblem", problem: reply.value };
              break;
            default:
              problems = [
                t(locale, settingUp ? "vaultSaveFailed" : "vaultReadFailed"),
              ];
              if (settingUp) void readStatus();
          }
        },
      );
    } finally {
      busy = false;
    }
  }
</script>

<PageFrame title={t(locale, "vaultTitle")}>
  {#if status === "PrivateLocked"}
    <p>{t(locale, "vaultPrivateLocked")}</p>
    <button onclick={() => (current.page = { name: "private", household })}>
      {t(locale, "privateTitle")}
    </button>
  {:else if vaultAccess.lockFailed}
    <p role="alert">{t(locale, "vaultLockFailed")}</p>
    <button onclick={lockVault}>{t(locale, "lockNow")}</button>
  {:else if vaultAccess.pendingLocks > 0}
    <p>{t(locale, "vaultLocking")}</p>
  {:else if status === "Open"}
    <p>{t(locale, "vaultOpen")}</p>
    <button onclick={lockVault}>{t(locale, "lockNow")}</button>
  {:else if status === "NotSetUp" || status === "Locked"}
    {#if status === "NotSetUp"}
      <p>{t(locale, "vaultIntro")}</p>
      <p>{t(locale, "vaultPasswordAdvice")}</p>
    {/if}
    <form onsubmit={submit}>
      <Field
        label={t(
          locale,
          status === "NotSetUp" ? "vaultNewPassword" : "vaultPassword",
        )}
        bind:value={password}
        type="password"
        autocomplete={status === "NotSetUp"
          ? "new-password"
          : "current-password"}
        disabled={busy}
      />
      {#if status === "NotSetUp"}
        <p>
          <label>
            <input
              type="checkbox"
              bind:checked={lossConfirmed}
              disabled={busy}
            />
            {t(locale, "vaultLoss")}
          </label>
        </p>
      {/if}
      <button disabled={busy || password === ""}>
        {t(
          locale,
          busy
            ? "opening"
            : status === "NotSetUp"
              ? "vaultSetUp"
              : "vaultUnlock",
        )}
      </button>
    </form>
    {#if busy}
      <p><button onclick={lockVault}>{t(locale, "lockNow")}</button></p>
    {/if}
  {/if}
  {#each problems as problem (problem)}
    <p role="alert">{problem}</p>
  {/each}
  <p>
    <button
      class="quiet"
      onclick={() => (current.page = { name: "today", household })}
    >
      {t(locale, "backToToday")}
    </button>
  </p>
</PageFrame>
