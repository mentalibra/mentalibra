<script lang="ts">
  import { leaving, standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import TaskForm from "#lib/tasks/TaskForm.svelte";
  import {
    newDraft,
    showTasks,
    type PersonName,
    type TaskFilter,
  } from "#lib/tasks/tasks.ts";
  import Field from "#lib/household/Field.svelte";
  import ItemFields from "./ItemFields.svelte";
  import ItemForm from "./ItemForm.svelte";
  import ItemRowView from "./ItemRowView.svelte";
  import ListForm from "./ListForm.svelte";
  import {
    addListItem,
    checkOffListItem,
    itemKey,
    keepChecked,
    removeListItem,
    resetList,
    showList,
    suggestItems,
    taskFilterOf,
    turnItemIntoTask,
    toggled,
    uncheckListItem,
    undoListReset,
    type ChangeListOutcome,
    type ItemRow,
    type ItemTask,
    type ListKey,
    type ListProblem,
    type ListReset,
    type ListSummary,
    type Urgency,
  } from "./lists.ts";

  type Props = {
    list: ListKey;
    household: HouseholdSummary;
    onclose: () => void;
    onopen: (list: ListKey) => void;
    ondelete: (list: ListSummary) => void;
    /** Leads to the task an entry was turned into. */
    onopentask: (taskId: string, filter: TaskFilter) => void;
  };

  let { list, household, onclose, onopen, ondelete, onopentask }: Props =
    $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  const taskTexts: Record<ItemTask, MessageKey> = {
    Open: "itemIsTask",
    Done: "itemIsDoneTask",
    Trash: "itemIsTrashedTask",
    OutOfSight: "itemIsTask",
  };
  let shown = $state.raw<ListSummary | null>(null);
  let failed = $state(false);
  let isMissing = $state(false);
  let view = $state<"list" | "rename" | "copy" | "edit" | "task">("list");
  /** The entry on the form. */
  let chosen = $state.raw<ItemRow | null>(null);
  let persons = $state.raw<PersonName[]>([]);
  /** What was checked off here since the page was opened. */
  let checked = $state.raw<ReadonlySet<string>>(new Set());
  /** What was just removed, as long as it can be undone here. */
  let removed = $state.raw<ItemRow | null>(null);
  /** The same for the whole list. */
  let reset = $state.raw<ListReset | null>(null);
  let problem = $state<MessageKey | null>(null);

  let text = $state("");
  let store = $state("");
  let urgency = $state<Urgency | null>(null);
  let invalid = $state<ListProblem | null>(null);
  let busy = $state(false);

  const isShopping = $derived(shown?.kind === "Shopping");
  const done = $derived(
    (shown?.done_items ?? []).filter((row) => !checked.has(itemKey(row))),
  );
  const suggestions = $derived(suggestItems(text, shown?.done_items ?? []));
  const title = $derived(
    view === "rename"
      ? t(locale, "renameList")
      : view === "copy"
        ? t(locale, "copyList")
        : view === "edit"
          ? t(locale, "editItem")
          : view === "task"
            ? t(locale, "turnIntoTask")
            : (shown?.name ?? ""),
  );

  async function load() {
    try {
      const summary = await showList(list);
      isMissing = summary === null;
      failed = false;
      if (!summary) {
        shown = null;
        return;
      }
      const rows = (items: ItemRow[]) => [{ store: null, items }];
      const [{ items } = { items: [] }] = keepChecked(
        rows(shown?.open_items ?? []),
        rows(summary.open_items),
        checked,
      );
      shown = { ...summary, open_items: items };
    } catch {
      failed = true;
    }
  }

  async function change(changing: Promise<ChangeListOutcome>) {
    problem = null;
    removed = null;
    reset = null;
    try {
      const outcome = await changing;
      if (outcome.kind === "Missing") problem = "itemMissing";
      await load();
      return outcome.kind === "Saved";
    } catch {
      problem = "listNotSaved";
      return false;
    }
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    invalid = null;
    problem = null;
    try {
      const outcome = await addListItem(list, {
        text,
        store: (isShopping && store) || null,
        urgency: isShopping ? urgency : null,
      });
      if (outcome.kind === "Invalid") invalid = outcome.value;
      else if (outcome.kind === "Saved") {
        // The store stays: mostly the next one is from there, too.
        text = "";
        urgency = null;
      }
      await load();
    } catch {
      problem = "listNotSaved";
    } finally {
      busy = false;
    }
  }

  async function toggle(row: ItemRow) {
    const before = checked;
    const isChecked = checked.has(itemKey(row));
    checked = toggled(checked, itemKey(row));
    const changing = isChecked ? uncheckListItem : checkOffListItem;
    if (!(await change(changing(row.key)))) checked = before;
  }

  async function bringBack(row: ItemRow) {
    if (await change(uncheckListItem(row.key))) text = "";
  }

  async function remove(row: ItemRow) {
    if (await change(removeListItem(row.key))) removed = row;
  }

  async function startAnew() {
    problem = null;
    removed = null;
    try {
      const outcome = await resetList(list);
      checked = new Set();
      if (outcome.kind === "Missing") problem = "listMissing";
      else reset = outcome.value;
      await load();
    } catch {
      problem = "listNotSaved";
    }
  }

  /** The form of a task needs to know who there is. */
  async function openTaskForm() {
    try {
      persons = (await showTasks("Mine")).persons;
      view = "task";
    } catch {
      view = "list";
      problem = "listsNotShown";
    }
  }

  function finish() {
    view = "list";
    chosen = null;
    void load();
  }

  // Undoing is offered for a while.
  $effect(() => {
    if (!removed && !reset) return;
    const timer = setTimeout(() => (removed = reset = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  // The back button of Android leads to the other lists. A form brings its
  // own way back.
  $effect(() => {
    if (view !== "list") return;
    const hasChanges = () => text.trim() !== "";
    return standInTheWay({ hasChanges, close: onclose });
  });

  // What is private must not stay on the screen.
  $effect(() => {
    if (list.is_private && !privateArea.open) onclose();
  });

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });
</script>

<PageFrame {title}>
  {#if view === "rename" && shown}
    <ListForm
      list={{ key: list, name: shown.name }}
      onsaved={finish}
      onclose={finish}
    />
  {:else if view === "copy" && shown}
    <p>{t(locale, "copyListIntro")}</p>
    <ListForm
      list={{ key: list, name: shown.name }}
      copies
      onsaved={onopen}
      onclose={finish}
    />
  {:else if view === "edit" && shown && chosen}
    <ItemForm
      row={chosen}
      kind={shown.kind}
      knownStores={shown.known_stores}
      onsaved={finish}
      onclose={finish}
      ontask={openTaskForm}
    />
  {:else if view === "task" && chosen}
    {@const row = chosen}
    <p>{t(locale, row.key.is_private ? "taskFromPrivate" : "taskFromList")}</p>
    <TaskForm
      {persons}
      draft={{
        ...newDraft(persons, row.key.is_private ? "Private" : "Shared"),
        title: row.draft.text,
      }}
      create={(input) => turnItemIntoTask(row.key, input)}
      onsaved={finish}
      onclose={finish}
    />
  {:else}
    <button class="quiet" onclick={onclose}>{t(locale, "backToLists")}</button>
    {#if failed}
      <p role="alert">{t(locale, "listsNotShown")}</p>
      <button onclick={load}>{t(locale, "tryAgain")}</button>
    {/if}
    {#if isMissing}
      <p role="alert">{t(locale, "listMissing")}</p>
    {/if}
    {#if shown}
      {@const summary = shown}
      {#if list.is_private}
        <p>{t(locale, "privateMark")}</p>
      {/if}
      <form
        novalidate
        onsubmit={add}
        oninput={() => {
          invalid = null;
          leaving.asked = false;
        }}
      >
        <div class="add">
          <Field
            label={t(locale, "newItem")}
            problem={invalid
              ? t(
                  locale,
                  invalid === "TextMissing" ? "itemTextMissing" : "textTooLong",
                )
              : undefined}
            bind:value={text}
            autocomplete="off"
            enterkeyhint="done"
          />
          <button disabled={busy}>{t(locale, "addItem")}</button>
        </div>
        {#if suggestions.length > 0}
          <div class="chips" role="group" aria-label={t(locale, "again")}>
            {#each suggestions as row (itemKey(row))}
              <button
                type="button"
                class="quiet"
                onclick={() => bringBack(row)}
              >
                {t(locale, "againItem").replace("{text}", () => row.draft.text)}
              </button>
            {/each}
          </div>
        {/if}
        {#if isShopping}
          <details>
            <summary>
              {store.trim() || t(locale, "anyStore")}
              {#if urgency}
                · {t(
                  locale,
                  urgency === "Soon" ? "urgencySoon" : "urgencySomeTime",
                )}
              {/if}
            </summary>
            <ItemFields
              knownStores={summary.known_stores}
              bind:store
              bind:urgency
            />
          </details>
        {/if}
      </form>
      {#if leaving.asked}
        <p role="alert">{t(locale, "discardInput")}</p>
        <button class="quiet" onclick={onclose}>{t(locale, "discard")}</button>
      {/if}
      {#if problem}
        <p role="alert">{t(locale, problem)}</p>
      {/if}
      <ul>
        {#each summary.open_items as row (itemKey(row))}
          <ItemRowView
            {row}
            checked={checked.has(itemKey(row))}
            oncheck={() => toggle(row)}
            onedit={() => {
              chosen = row;
              view = "edit";
            }}
            showsStore={isShopping}
          >
            {#if !checked.has(itemKey(row))}
              <button
                class="icon"
                aria-label={t(locale, "removeItem").replace(
                  "{text}",
                  () => row.draft.text,
                )}
                onclick={() => remove(row)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M6 6l12 12M18 6L6 18" />
                </svg>
              </button>
            {/if}
          </ItemRowView>
        {/each}
      </ul>
      {#if summary.open_items.length === 0}
        <p class="empty">{t(locale, "listEmpty")}</p>
      {/if}
      {#if done.length > 0}
        <details>
          <summary>
            {t(locale, "doneItems").replace("{count}", String(done.length))}
          </summary>
          <ul>
            {#each done as row (itemKey(row))}
              <ItemRowView {row} checked showsStore={isShopping}>
                {#if row.task}
                  {@const task = row.task}
                  <span>{t(locale, taskTexts[task])}</span>
                  {#if task !== "OutOfSight"}
                    <button
                      class="quiet"
                      onclick={() =>
                        onopentask(row.key.item_id, taskFilterOf[task])}
                    >
                      {t(locale, "toTask")}
                    </button>
                  {/if}
                {/if}
                <button
                  class="quiet"
                  aria-label={t(locale, "againItem").replace(
                    "{text}",
                    () => row.draft.text,
                  )}
                  onclick={() => change(uncheckListItem(row.key))}
                >
                  {t(locale, "again")}
                </button>
              </ItemRowView>
            {/each}
          </ul>
        </details>
      {/if}
      {#if summary.done_items.some((row) => row.task === null)}
        <button class="quiet" onclick={startAnew}>
          {t(locale, "resetList")}
        </button>
      {/if}
      <button class="quiet" onclick={() => (view = "copy")}>
        {t(locale, "copyList")}
      </button>
      <button class="quiet" onclick={() => (view = "rename")}>
        {t(locale, "rename")}
      </button>
      <button class="quiet" onclick={() => ondelete(summary)}>
        {t(locale, "deleteList")}
      </button>
      {#if removed}
        {@const row = removed}
        <div class="undo" role="status">
          <span>
            {t(locale, "itemRemoved").replace("{text}", () => row.draft.text)}
          </span>
          <button
            class="quiet"
            onclick={() => change(addListItem(list, row.draft))}
          >
            {t(locale, "undo")}
          </button>
        </div>
      {:else if reset}
        {@const done = reset}
        <div class="undo" role="status">
          <span>{t(locale, "listWasReset")}</span>
          <button
            class="quiet"
            onclick={() => change(undoListReset(list, done))}
          >
            {t(locale, "undo")}
          </button>
        </div>
      {/if}
    {/if}
  {/if}
</PageFrame>

<style>
  .add {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 0 0.75rem;
  }

  .add > :global(.field) {
    flex: 1 1 12rem;
  }

  .add > button {
    overflow-wrap: anywhere;
    margin: 1rem 0 0;
  }

  summary {
    min-height: var(--touch-size);
    align-content: center;
    margin-top: 0.5rem;
  }
</style>
