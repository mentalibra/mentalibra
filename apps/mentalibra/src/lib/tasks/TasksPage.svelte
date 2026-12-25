<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import type { ListKey } from "#lib/lists/lists.ts";
  import AssignForm from "./AssignForm.svelte";
  import TaskForm from "./TaskForm.svelte";
  import TaskRowView from "./TaskRowView.svelte";
  import {
    assignTask,
    completeTask,
    deleteTask,
    filterLabels,
    groupLabels,
    groupRows,
    newDraft,
    reopenTask,
    restoreTask,
    rowKey,
    showTasks,
    taskFilters,
    visibleRows,
    withCompleted,
    type AssignmentScope,
    type CompletedRow,
    type ChangeTaskOutcome,
    type TaskFilter,
    type TaskRow,
    type TasksSummary,
  } from "./tasks.ts";

  type Props = {
    household: HouseholdSummary;
    /** The task to begin with, and where it is. */
    begin?: { taskId: string; filter: TaskFilter } | null;
    onopenlist: (list: ListKey) => void;
  };

  let { household, begin = null, onopenlist }: Props = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  // svelte-ignore state_referenced_locally
  let filter = $state<TaskFilter>(begin?.filter ?? "Mine");
  let shown = $state<TasksSummary | null>(null);
  let failed = $state(false);
  let creating = $state(false);
  let editing = $state<TaskRow | null>(null);

  /** What was just deleted, as long as it can be undone here. */
  let deleted = $state<TaskRow | null>(null);
  /** Key of the row that is being handed over. */
  let assigning = $state<string | null>(null);
  /** What was completed here since the page or the filter changed. */
  let completed = $state<CompletedRow[]>([]);
  let problem = $state<MessageKey | null>(null);

  const crossedOut = $derived(new Set(completed.map(({ row }) => rowKey(row))));
  const rows = $derived(
    visibleRows(withCompleted(shown?.rows ?? [], completed), privateArea.open),
  );
  const title = $derived<MessageKey>(
    creating
      ? "newTask"
      : editing
        ? "editTaskTitle"
        : filter === "Trash"
          ? "trash"
          : "tasksTitle",
  );
  const needsPin = $derived(filter === "Private" && !privateArea.open);

  const withTitle = (key: MessageKey, row: TaskRow) =>
    t(locale, key).replace("{title}", () => row.title);

  const isWanted = (row: TaskRow) => row.task_id === begin?.taskId;

  async function load(wanted: TaskFilter) {
    try {
      const summary = await showTasks(wanted);
      if (wanted !== filter) return; // Another filter was chosen meanwhile.
      shown = summary;
      failed = false;
    } catch {
      failed = true;
    }
  }

  function choose(name: TaskFilter) {
    filter = name;
    deleted = null;
    completed = [];
    assigning = null;
    problem = null;
  }

  async function change(changing: Promise<ChangeTaskOutcome>) {
    deleted = null;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome === "Missing") problem = "taskMissing";
      await load(filter);
      return outcome === "Saved";
    } catch {
      problem = "taskNotSaved";
      return false;
    }
  }

  async function remove(row: TaskRow) {
    if (await change(deleteTask(row))) deleted = row;
  }

  async function complete(row: TaskRow) {
    const index = rows.indexOf(row);
    const before = completed;
    // First, so that the row does not vanish in between.
    completed = [...completed, { row, index }];
    if (!(await change(completeTask(row)))) completed = before;
  }

  async function reopen(row: TaskRow) {
    if (await change(reopenTask(row))) {
      completed = completed.filter((done) => rowKey(done.row) !== rowKey(row));
    }
  }

  async function assign(
    row: TaskRow,
    assignee: string | null,
    scope: AssignmentScope,
  ) {
    if (await change(assignTask(row, assignee, scope))) assigning = null;
  }

  // What is private must not stay on the screen.
  $effect(() => {
    if (!privateArea.open && editing?.is_private) editing = null;
  });

  // Undoing is offered for a while. After that the trash still has the task.
  $effect(() => {
    if (!deleted) return;
    const timer = setTimeout(() => (deleted = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  function finish() {
    creating = false;
    editing = null;
    void load(filter);
  }

  $effect(() => {
    // Read again whenever a sync brings another household state, or the
    // private area opens or closes.
    void household;
    void privateArea.open;
    void load(filter);
  });
</script>

{#snippet notice()}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
{/snippet}

{#snippet lockedHint()}
  {#if !privateArea.open}
    <p class="hint">{t(locale, "privateTasksLocked")}</p>
  {/if}
{/snippet}

<PageFrame title={t(locale, title)}>
  {#if failed}
    <p role="alert">{t(locale, "tasksNotShown")}</p>
    <button onclick={() => load(filter)}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if creating && shown}
    <TaskForm
      persons={shown.persons}
      draft={newDraft(
        shown.persons,
        filter === "Private" ? "Private" : "Shared",
      )}
      onsaved={finish}
      onclose={finish}
    />
  {:else if editing && shown}
    <TaskForm
      persons={shown.persons}
      row={editing}
      draft={editing.draft}
      onsaved={finish}
      onclose={finish}
    />
  {:else if shown && filter === "Trash"}
    <p>{t(locale, "trashIntro")}</p>
    <button class="quiet" onclick={() => choose("Mine")}>
      {t(locale, "backToTasks")}
    </button>
    {@render notice()}
    <ul>
      {#each rows as row (row.task_id)}
        <TaskRowView {row} isWanted={isWanted(row)} {onopenlist}>
          <button
            class="quiet"
            aria-label={withTitle("restoreTask", row)}
            onclick={() => change(restoreTask(row))}
          >
            {t(locale, "bringBack")}
          </button>
        </TaskRowView>
      {:else}
        <li class="empty">{t(locale, "noTasks")}</li>
      {/each}
    </ul>
    {@render lockedHint()}
  {:else if shown}
    <div class="filters" role="group" aria-label={t(locale, "taskFilters")}>
      {#each taskFilters as name (name)}
        <button
          class="quiet"
          aria-pressed={filter === name}
          onclick={() => choose(name)}
        >
          {t(locale, filterLabels[name])}
        </button>
      {/each}
    </div>
    {#if needsPin}
      <p>{t(locale, "privateTasksLocked")}</p>
      <PrivatePinForm />
    {:else}
      <button class="new" onclick={() => (creating = true)}>
        {t(locale, "newTask")}
      </button>
      {@render notice()}
      {#if filter === "Done" && rows.length > 0}
        <ul>
          {#each rows as row (rowKey(row))}
            <TaskRowView {row} isWanted={isWanted(row)} {onopenlist}>
              {#if row.completion?.can_reopen}
                <button
                  class="quiet"
                  aria-label={withTitle("reopenTask", row)}
                  onclick={() => reopen(row)}
                >
                  {t(locale, "reopen")}
                </button>
              {/if}
            </TaskRowView>
          {/each}
        </ul>
      {/if}
      {#each filter === "Done" ? [] : groupRows(rows) as { group, rows: rowsOfGroup } (group)}
        <h2>{t(locale, groupLabels[group])}</h2>
        <ul>
          {#each rowsOfGroup as row (rowKey(row))}
            {@const isDone = crossedOut.has(rowKey(row))}
            <TaskRowView
              {row}
              isWanted={isWanted(row)}
              {onopenlist}
              crossedOut={isDone}
              onedit={isDone ? undefined : () => (editing = row)}
            >
              {#snippet before()}
                {#if !row.has_unreadable_due}
                  <button
                    class="icon check"
                    role="checkbox"
                    aria-checked={isDone}
                    aria-label={withTitle("completeTask", row)}
                    onclick={() => (isDone ? reopen(row) : complete(row))}
                  >
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <circle cx="12" cy="12" r="9" />
                      {#if isDone}<path d="M8 12.5l3 3l5-6" />{/if}
                    </svg>
                  </button>
                {/if}
              {/snippet}
              {#if isDone}
                <button class="quiet" onclick={() => reopen(row)}>
                  {t(locale, "undo")}
                </button>
              {:else}
                {#if !row.is_private}
                  <button
                    class="icon"
                    aria-label={withTitle("assignTask", row)}
                    aria-expanded={assigning === rowKey(row)}
                    onclick={() =>
                      (assigning =
                        assigning === rowKey(row) ? null : rowKey(row))}
                  >
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <circle cx="12" cy="8" r="3.5" />
                      <path d="M5 20c0-4 3-6.5 7-6.5s7 2.5 7 6.5" />
                    </svg>
                  </button>
                {/if}
                <button
                  class="icon"
                  aria-label={withTitle("deleteTask", row)}
                  onclick={() => remove(row)}
                >
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path
                      d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5"
                    />
                  </svg>
                </button>
              {/if}
            </TaskRowView>
            {#if assigning === rowKey(row) && !isDone}
              <li>
                <AssignForm
                  {row}
                  persons={shown.persons}
                  onassign={(assignee, scope) => assign(row, assignee, scope)}
                  onclose={() => (assigning = null)}
                />
              </li>
            {/if}
          {/each}
        </ul>
      {/each}
      {#if rows.length === 0}
        <p class="empty">{t(locale, "noTasks")}</p>
      {/if}
      {@render lockedHint()}
      <button class="quiet" onclick={() => choose("Trash")}>
        {t(locale, "trash")}
      </button>
    {/if}
  {/if}
  {#if deleted && (privateArea.open || !deleted.is_private)}
    {@const row = deleted}
    <div class="undo" role="status">
      <span>
        {withTitle("taskDeleted", row)}
      </span>
      <button class="quiet" onclick={() => change(restoreTask(row))}>
        {t(locale, "undo")}
      </button>
    </div>
  {/if}
</PageFrame>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-top: 1rem;
  }

  .filters button {
    margin: 0;
    padding: 0.4rem 1rem;
    border-color: var(--line);
  }

  .filters button[aria-pressed="true"] {
    color: var(--on-accent);
    background: var(--accent);
    border-color: var(--accent);
  }

  .new {
    margin-top: 1rem;
  }

  h2 {
    font-size: 1.1rem;
    margin: 1.75rem 0 0;
  }

  ul {
    list-style: none;
    margin: 0.25rem 0 0;
    padding: 0;
  }

  .icon {
    width: var(--touch-size);
    padding: 0;
    color: inherit;
    background: transparent;
  }

  .check {
    margin-left: -0.8rem;
  }

  svg {
    display: block;
    width: 1.4rem;
    height: 1.4rem;
    margin: auto;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  /* Above the tabs, wherever the list is scrolled to. */
  .undo {
    position: sticky;
    bottom: 6rem;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-top: 1.5rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
  }

  .undo span {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .undo button {
    margin: 0;
  }

  .empty,
  .hint {
    margin-top: 1.5rem;
  }

  .hint {
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>
