<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { greetingKey, pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import PageFrame from "./PageFrame.svelte";
  import {
    adviseNewSheet,
    dismissRecoveryNotices,
    showRecoveryNotices,
    type RecoveryNotices,
  } from "./recovery.ts";
  import SpikeLinks from "./SpikeLinks.svelte";
  import type { HouseholdSummary } from "./setup.ts";

  type AppInfo = { version: string; core_version: string };

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let info = $state<AppInfo | null>(null);
  let sheetAdvised = $state(false);
  let notices = $state<RecoveryNotices | null>(null);
  const hasNotices = $derived(
    notices !== null &&
      (notices.sheet_joins.length > 0 || notices.sheet_replaced),
  );

  $effect(() => {
    invoke<AppInfo>("app_info")
      .then((result) => (info = result))
      .catch(() => (info = null));
  });

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    adviseNewSheet()
      .then((advised) => (sheetAdvised = advised))
      .catch(() => (sheetAdvised = false));
    showRecoveryNotices()
      .then((news) => (notices = news))
      .catch(() => (notices = null));
  });

  const dismiss = (read: RecoveryNotices) =>
    dismissRecoveryNotices(read)
      .then(showRecoveryNotices)
      .then((news) => (notices = news))
      .catch(() => {});
</script>

<PageFrame title={t(locale, greetingKey(new Date()))}>
  <p>{household.household_name}: {household.member_names.join(", ")}</p>
  {#if hasNotices && notices}
    <section role="status">
      {#each notices.sheet_joins as joined (joined.device_id)}
        <p>
          {t(locale, "sheetJoinNotice")}
          {joined.device_name} ({joined.member_name})
        </p>
      {/each}
      {#if notices.sheet_replaced}
        <p>{t(locale, "sheetReplaced")}</p>
      {/if}
      <button class="quiet" onclick={() => notices && dismiss(notices)}>
        {t(locale, "noticesRead")}
      </button>
    </section>
  {/if}
  {#if sheetAdvised}
    <p role="status">{t(locale, "newSheetAdvised")}</p>
  {:else if !hasNotices}
    <p>{t(locale, "nothingToday")}</p>
  {/if}
  <button
    class="quiet"
    onclick={() => (current.page = { name: "private", household })}
  >
    {t(locale, "privateTitle")}
  </button>
  <button
    class="quiet"
    onclick={() => (current.page = { name: "vault", household })}
  >
    {t(locale, "vaultTitle")}
  </button>
  <button
    class="quiet"
    onclick={() => (current.page = { name: "pairing", household })}
  >
    {t(locale, "devicesTitle")}
  </button>
  <button
    class="quiet"
    onclick={() => (current.page = { name: "recoverySheet", household })}
  >
    {t(locale, "newSheet")}
  </button>

  <footer>
    {#if info}
      <p>{t(locale, "version")} {info.version}</p>
    {/if}
    <SpikeLinks />
  </footer>
</PageFrame>

<style>
  footer {
    margin-top: 3rem;
    font-size: 0.8rem;
    opacity: 0.75;
  }
</style>
