<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import ItemRowView from "./ItemRowView.svelte";
  import {
    checkOffListItem,
    itemKey,
    keepChecked,
    showShopping,
    toggled,
    uncheckListItem,
    type ItemRow,
    type ShoppingSummary,
  } from "./lists.ts";

  type Props = { household: HouseholdSummary; onclose: () => void };

  let { household, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  let store = $state<string | null>(null);
  let shown = $state.raw<ShoppingSummary | null>(null);
  /** What was checked off here since the page or the store changed. */
  let checked = $state.raw<ReadonlySet<string>>(new Set());
  let problem = $state<MessageKey | null>(null);
  let failed = $state(false);

  // The chosen store stays there after its last entry was checked off.
  const stores = $derived(
    store !== null && !shown?.stores.includes(store)
      ? [store, ...(shown?.stores ?? [])]
      : (shown?.stores ?? []),
  );
  // What is private must not stay on the screen.
  const groups = $derived(
    (shown?.groups ?? [])
      .map(({ store, items }) => ({
        store,
        items: items.filter((row) => privateArea.open || !row.key.is_private),
      }))
      .filter(({ items }) => items.length > 0),
  );

  async function load(wanted: string | null) {
    try {
      const summary = await showShopping(wanted);
      if (wanted !== store) return; // Another store was chosen meanwhile.
      const before = shown?.groups ?? [];
      shown = {
        ...summary,
        groups: keepChecked(before, summary.groups, checked),
      };
      failed = false;
    } catch {
      failed = true;
    }
  }

  function choose(name: string | null) {
    store = name;
    checked = new Set();
    problem = null;
  }

  async function toggle(row: ItemRow) {
    const before = checked;
    const isChecked = checked.has(itemKey(row));
    checked = toggled(checked, itemKey(row));
    problem = null;
    try {
      const change = isChecked ? uncheckListItem : checkOffListItem;
      const outcome = await change(row.key);
      if (outcome.kind === "Missing") {
        checked = before;
        problem = "itemMissing";
      }
      await load(store);
    } catch {
      checked = before;
      problem = "listNotSaved";
    }
  }

  $effect(() => {
    // Read again whenever a sync brings another household state, or the
    // private area opens or closes.
    void household;
    void privateArea.open;
    void load(store);
  });
</script>

<PageFrame title={t(locale, "shoppingTitle")}>
  <button class="quiet" onclick={onclose}>{t(locale, "backToLists")}</button>
  {#if failed}
    <p role="alert">{t(locale, "listsNotShown")}</p>
    <button onclick={() => load(store)}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if stores.length > 0}
    <div class="chips" role="group" aria-label={t(locale, "whichStore")}>
      <button
        class="quiet"
        aria-pressed={store === null}
        onclick={() => choose(null)}
      >
        {t(locale, "allStores")}
      </button>
      {#each stores as name (name)}
        <button
          class="quiet"
          aria-pressed={store === name}
          onclick={() => choose(name)}
        >
          {name}
        </button>
      {/each}
    </div>
  {/if}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#each groups as group (group.store)}
    {#if store === null && stores.length > 0}
      <h2>{group.store ?? t(locale, "anyStore")}</h2>
    {/if}
    <ul>
      {#each group.items as row (itemKey(row))}
        <ItemRowView
          {row}
          checked={checked.has(itemKey(row))}
          oncheck={() => toggle(row)}
          showsStore={false}
          showsList
        />
      {/each}
    </ul>
  {:else}
    {#if shown}<p class="empty">{t(locale, "nothingToBuy")}</p>{/if}
  {/each}
  {#if !privateArea.open}
    <p class="hint">{t(locale, "privateTasksLocked")}</p>
  {/if}
</PageFrame>
