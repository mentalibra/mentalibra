<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    lastSuccessText,
    nextRunText,
    onBackgroundWorkDone,
    requestJob,
    showBackgroundWork,
    stateText,
    type BackgroundRow,
  } from "./background.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let loaded = $state.raw<{ rows: BackgroundRow[]; isOpen: boolean } | null>(
    null,
  );
  /** Private calendars have a name only while their area is open. */
  const rows = $derived(
    loaded?.isOpen === privateArea.open ? loaded.rows : null,
  );
  let readAt = $state(0);
  let failed = $state(false);
  /** What was asked for here and is not done yet. */
  let requested = $state<string[]>([]);

  async function load() {
    const isOpen = privateArea.open;
    try {
      const work = await showBackgroundWork();
      loaded = { rows: work.rows, isOpen };
      readAt = Date.now();
      failed = false;
    } catch {
      failed = true;
    }
  }

  async function request(row: BackgroundRow) {
    requested = [...requested, row.job_id];
    try {
      await requestJob(row.job_id);
    } catch {
      requested = [];
      failed = true;
    }
  }

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void privateArea.open;
    void load();
  });

  $effect(() => {
    const listening = onBackgroundWorkDone(() => {
      requested = [];
      void load();
    });
    return () => void listening.then((stop) => stop());
  });
</script>

<PageFrame title={t(locale, "backgroundTitle")}>
  <p>{t(locale, "backgroundIntro")}</p>
  {#if failed}
    <p role="alert">{t(locale, "backgroundNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if rows}
    <ul>
      {#each rows as row, index (`${index} ${row.job_id}`)}
        {@const state = stateText(locale, row.state)}
        {@const isRequested = requested.includes(row.job_id)}
        <li>
          <strong>{row.name ?? t(locale, "jobUnnamed")}</strong>
          <span>{lastSuccessText(locale, row)}</span>
          <span>{nextRunText(locale, row, readAt)}</span>
          {#if state}<p role="status">{state}</p>{/if}
          {#if row.state.kind !== "UnknownKind"}
            <button
              class="quiet"
              disabled={isRequested}
              aria-label={`${t(locale, "jobNow")}: ${row.name ?? t(locale, "jobUnnamed")}`}
              onclick={() => request(row)}
            >
              {t(locale, isRequested ? "jobRunning" : "jobNow")}
            </button>
          {/if}
        </li>
      {:else}
        <li>{t(locale, "noJobs")}</li>
      {/each}
    </ul>
  {/if}
</PageFrame>

<style>
  ul {
    list-style: none;
    margin: 1.25rem 0 0;
    padding: 0;
  }

  li {
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  li button {
    margin-top: 0.75rem;
  }

  span {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>
