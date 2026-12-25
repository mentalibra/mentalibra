<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { greetingKey, pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import DisputedRemovalView from "./DisputedRemovalView.svelte";
  import {
    describeDevice,
    showDisputedRemovals,
    type DisputedRemoval,
  } from "./disputes.ts";
  import PageFrame from "./PageFrame.svelte";
  import {
    adviseNewSheet,
    dismissRecoveryNotices,
    showRecoveryNotices,
    type RecoveryNotices,
  } from "./recovery.ts";
  import SpikeLinks from "./SpikeLinks.svelte";
  import type { HouseholdSummary } from "./setup.ts";
  import { listSyncNotices, syncNoticeText, type SyncNotice } from "./sync.ts";

  type AppInfo = { version: string; core_version: string };

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let info = $state<AppInfo | null>(null);
  let sheetAdvised = $state(false);
  let notices = $state<RecoveryNotices | null>(null);
  let syncNotices = $state<SyncNotice[]>([]);
  let disputed = $state<DisputedRemoval[]>([]);
  const unanswered = $derived(
    disputed.filter((removal) => removal.counts === null),
  );
  const hasNotices = $derived(
    notices !== null &&
      (notices.sheet_joins.length > 0 ||
        notices.dropped_devices.length > 0 ||
        notices.sheet_replaced),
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
    listSyncNotices()
      .then((result) => (syncNotices = result))
      .catch(() => (syncNotices = []));
    showDisputedRemovals()
      .then((result) => (disputed = result))
      .catch(() => (disputed = []));
  });

  const dismiss = (read: RecoveryNotices) =>
    dismissRecoveryNotices(read)
      .then(showRecoveryNotices)
      .then((news) => (notices = news))
      .catch(() => {});
</script>

<PageFrame title={t(locale, greetingKey(new Date()))}>
  <p>{household.household_name}: {household.member_names.join(", ")}</p>
  {#if unanswered.length > 0}
    <section>
      <h2>{t(locale, "disputeTitle")}</h2>
      <p>{t(locale, "disputeIntro")}</p>
      {#key unanswered.map((removal) => removal.entry_id).join()}
        <DisputedRemovalView
          removals={unanswered}
          ondecided={(decided) => (disputed = decided)}
        />
      {/key}
    </section>
  {/if}
  {#if hasNotices && notices}
    <section role="status">
      {#each notices.sheet_joins as joined (joined.device_id)}
        <p>
          {t(locale, "sheetJoinNotice")}
          {joined.device_name} ({joined.member_name})
        </p>
      {/each}
      {#each notices.dropped_devices as device (device.device_id)}
        <p>
          {describeDevice(locale, device)}
          {t(locale, "droppedNotice")}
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
  {#each syncNotices as notice, index (index)}
    <p role="status">{syncNoticeText(locale, notice)}</p>
  {/each}
  {#if sheetAdvised}
    <p role="status">{t(locale, "newSheetAdvised")}</p>
  {:else if !hasNotices && syncNotices.length === 0 && unanswered.length === 0}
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
