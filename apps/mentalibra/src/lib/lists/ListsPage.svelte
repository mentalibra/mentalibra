<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import type { TaskFilter } from "#lib/tasks/tasks.ts";
  import ListForm from "./ListForm.svelte";
  import ListPage from "./ListPage.svelte";
  import "./lists.css";
  import {
    deleteList,
    restoreList,
    showLists,
    type ChangeListOutcome,
    type ListFilter,
    type ListKey,
    type ListsSummary,
  } from "./lists.ts";
  import ShoppingPage from "./ShoppingPage.svelte";

  type Props = {
    household: HouseholdSummary;
    /** The list to begin with. */
    begin?: ListKey | null;
    onopentask: (taskId: string, filter: TaskFilter) => void;
  };

  let { household, begin = null, onopentask }: Props = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  // svelte-ignore state_referenced_locally
  let opened = $state.raw<ListKey | "shopping" | null>(begin);
  let creating = $state(false);
  let filter = $state<ListFilter>("Active");
  let shown = $state.raw<ListsSummary | null>(null);
  let failed = $state(false);
  /** What was just deleted, as long as it can be undone here. */
  let deleted = $state.raw<{ key: ListKey; name: string } | null>(null);
  let problem = $state<MessageKey | null>(null);

  // What is private must not stay on the screen.
  const rows = $derived(
    (shown?.rows ?? []).filter(
      ({ key }) => privateArea.open || !key.is_private,
    ),
  );
  const title = $derived<MessageKey>(
    creating ? "newList" : filter === "Trash" ? "listTrash" : "listsTitle",
  );

  async function load(wanted: ListFilter) {
    try {
      const summary = await showLists(wanted);
      if (wanted !== filter) return; // Another one was chosen meanwhile.
      shown = summary;
      failed = false;
    } catch {
      failed = true;
    }
  }

  async function change(changing: Promise<ChangeListOutcome>) {
    deleted = null;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome.kind === "Missing") problem = "listMissing";
      await load(filter);
      return outcome.kind === "Saved";
    } catch {
      problem = "listNotSaved";
      return false;
    }
  }

  async function remove(list: { key: ListKey; name: string }) {
    opened = null;
    const { key, name } = list;
    if (await change(deleteList(key))) deleted = { key, name };
  }

  function choose(name: ListFilter) {
    filter = name;
    deleted = null;
    problem = null;
  }

  const close = () => (opened = null);

  // Undoing is offered for a while. After that the trash still has the list.
  $effect(() => {
    if (!deleted) return;
    const timer = setTimeout(() => (deleted = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  // The back button of Android closes what is open here first.
  $effect(() => {
    if (opened !== "shopping" && filter !== "Trash") return;
    return standInTheWay({
      hasChanges: () => false,
      close: opened ? close : () => choose("Active"),
    });
  });

  $effect(() => {
    // Read again whenever a sync brings another household state, or the
    // private area opens or closes.
    void household;
    void privateArea.open;
    if (opened === null) void load(filter);
  });
</script>

{#if opened === "shopping"}
  <ShoppingPage {household} onclose={close} />
{:else if opened}
  {#key opened.list_id}
    <ListPage
      list={opened}
      {household}
      onclose={close}
      onopen={(list) => (opened = list)}
      ondelete={remove}
      {onopentask}
    />
  {/key}
{:else}
  <PageFrame title={t(locale, title)}>
    {#if failed}
      <p role="alert">{t(locale, "listsNotShown")}</p>
      <button onclick={() => load(filter)}>{t(locale, "tryAgain")}</button>
    {/if}
    {#if creating}
      <ListForm
        onsaved={(key) => {
          creating = false;
          opened = key;
        }}
        onclose={() => {
          creating = false;
          void load(filter);
        }}
      />
    {:else if shown}
      {#if filter === "Trash"}
        <p>{t(locale, "listTrashIntro")}</p>
        <button class="quiet" onclick={() => choose("Active")}>
          {t(locale, "backToLists")}
        </button>
      {:else}
        <button onclick={() => (creating = true)}>
          {t(locale, "newList")}
        </button>
        {#if rows.some(({ kind }) => kind === "Shopping")}
          <button class="quiet" onclick={() => (opened = "shopping")}>
            {t(locale, "goShopping")}
          </button>
        {/if}
      {/if}
      {#if problem}
        <p role="alert">{t(locale, problem)}</p>
      {/if}
      <ul>
        {#each rows as row (row.key.list_id)}
          <li class="list">
            {#if filter === "Trash"}
              <strong>{row.name}</strong>
              <button
                class="quiet"
                aria-label={t(locale, "restoreTask").replace(
                  "{title}",
                  () => row.name,
                )}
                onclick={() => change(restoreList(row.key))}
              >
                {t(locale, "bringBack")}
              </button>
            {:else}
              <button class="open" onclick={() => (opened = row.key)}>
                <strong>{row.name}</strong>
                <span>
                  {[
                    row.kind === "Shopping" && t(locale, "listShopping"),
                    row.key.is_private && t(locale, "privateMark"),
                    row.first_items.join(", "),
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </button>
            {/if}
          </li>
        {:else}
          <li class="empty">
            {t(locale, filter === "Trash" ? "noTasks" : "noLists")}
          </li>
        {/each}
      </ul>
      {#if !privateArea.open}
        <p class="hint">{t(locale, "privateTasksLocked")}</p>
      {/if}
      {#if filter === "Active"}
        <button class="quiet" onclick={() => choose("Trash")}>
          {t(locale, "listTrash")}
        </button>
      {/if}
    {/if}
    {#if deleted && (privateArea.open || !deleted.key.is_private)}
      {@const list = deleted}
      <div class="undo" role="status">
        <span>
          {t(locale, "taskDeleted").replace("{title}", () => list.name)}
        </span>
        <button class="quiet" onclick={() => change(restoreList(list.key))}>
          {t(locale, "undo")}
        </button>
      </div>
    {/if}
  </PageFrame>
{/if}

<style>
  .list {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  .list strong {
    flex: 1 1 8rem;
    min-width: 0;
    font-weight: 600;
  }

  .list button {
    margin: 0.35rem 0;
  }

  .list .open {
    flex: 1;
    min-width: 0;
    padding: 0.5rem 0;
    color: inherit;
    text-align: start;
    background: transparent;
  }

  .open span {
    display: block;
    font-weight: 400;
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>
