<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/lists/lists.css";
  import SizeForm from "./SizeForm.svelte";
  import {
    groupByKind,
    kindText,
    removeSize,
    saveSize,
    showSizes,
    type SizeInput,
    type SizeRow,
    type SizesSummary,
  } from "./sizes.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  let shown = $state.raw<SizesSummary | null>(null);
  let creating = $state(false);
  let failed = $state(false);
  let problem = $state<MessageKey | null>(null);
  /** What was just removed, as long as it can be undone here. */
  let removed = $state.raw<SizeInput | null>(null);

  async function load() {
    try {
      shown = await showSizes();
      failed = false;
    } catch {
      failed = true;
    }
  }

  async function remove(personId: string, row: SizeRow) {
    removed = null;
    problem = null;
    try {
      const outcome = await removeSize(row.size_id);
      if (outcome === "Missing") problem = "sizeMissing";
      else {
        const { kind, value, measured_on } = row;
        removed = { person_id: personId, kind, value, measured_on };
      }
      await load();
    } catch {
      problem = "sizeNotSaved";
    }
  }

  async function bringBack(size: SizeInput) {
    removed = null;
    try {
      await saveSize(size);
      await load();
    } catch {
      problem = "sizeNotSaved";
    }
  }

  function since(row: SizeRow) {
    const day = new Date(`${row.measured_on}T00:00:00`);
    const text = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
    return t(locale, "sizeSince").replace("{day}", () => text.format(day));
  }

  const removeText = (name: string, row: SizeRow) =>
    t(locale, "sizeRemove")
      .replace("{value}", () => row.value)
      .replace("{kind}", () => kindText(locale, row.kind))
      .replace("{name}", () => name);

  $effect(() => {
    if (!removed) return;
    const timer = setTimeout(() => (removed = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });
</script>

<PageFrame title={t(locale, creating ? "newSize" : "sizesTitle")}>
  {#if failed}
    <p role="alert">{t(locale, "sizesNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if shown && creating}
    <SizeForm
      persons={shown.persons}
      today={shown.today}
      onsaved={() => {
        creating = false;
        void load();
      }}
      onclose={() => (creating = false)}
    />
  {:else if shown}
    <p>{t(locale, "sizesIntro")}</p>
    <button
      onclick={() => {
        removed = null;
        problem = null;
        creating = true;
      }}
    >
      {t(locale, "newSize")}
    </button>
    {#if problem}
      <p role="alert">{t(locale, problem)}</p>
    {/if}
    {#each shown.sizes as { person_id: personId, name, rows } (personId)}
      <h2>{name}</h2>
      {#each groupByKind(rows) as group (group[0]?.size_id)}
        <ul>
          {#each group as row (row.size_id)}
            <li class:latest={row.is_latest}>
              <span>
                {#if row.is_latest}
                  {kindText(locale, row.kind)} <strong>{row.value}</strong>
                {:else}
                  {row.value}
                {/if}
                <small>{since(row)}</small>
              </span>
              {#if row.is_from_answer}
                <small>{t(locale, "sizeFromAnswer")}</small>
              {:else}
                <button
                  class="quiet"
                  aria-label={removeText(name, row)}
                  onclick={() => remove(personId, row)}
                >
                  {t(locale, "feedRemove")}
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {/each}
    {:else}
      <p class="empty">{t(locale, "noSizes")}</p>
    {/each}
  {/if}
  {#if removed && !creating}
    {@const size = removed}
    <div class="undo" role="status">
      <span>
        {t(locale, "sizeRemoved").replace("{value}", () => size.value)}
      </span>
      <button class="quiet" onclick={() => bringBack(size)}>
        {t(locale, "undo")}
      </button>
    </div>
  {/if}
</PageFrame>

<style>
  li {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    overflow-wrap: anywhere;
  }

  li:not(.latest) {
    font-size: 0.9em;
    opacity: 0.85;
  }

  li span {
    flex: 1 1 auto;
    min-width: 0;
  }

  .latest strong {
    font-size: 1.25em;
  }

  small {
    display: block;
    font-size: 0.85em;
    opacity: 0.85;
  }

  li button {
    flex: none;
    margin: 0;
  }
</style>
