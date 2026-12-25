<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import TaskForm from "./TaskForm.svelte";
  import TaskRowView from "./TaskRowView.svelte";
  import {
    deleteTask,
    filterLabels,
    groupLabels,
    groupRows,
    restoreTask,
    showTasks,
    taskFilters,
    visibleRows,
    type ChangeTaskOutcome,
    type TaskFilter,
    type TaskRow,
    type TasksSummary,
  } from "./tasks.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  let filter = $state<TaskFilter>("Mine");
  let shown = $state<TasksSummary | null>(null);
  let failed = $state(false);
  let creating = $state(false);

  /** What was just deleted, as long as it can be undone here. */
  let deleted = $state<TaskRow | null>(null);
  let problem = $state<MessageKey | null>(null);

  const rows = $derived(visibleRows(shown?.rows ?? [], privateArea.open));
  const title = $derived<MessageKey>(
    creating ? "newTask" : filter === "Trash" ? "trash" : "tasksTitle",
  );
  const needsPin = $derived(filter === "Private" && !privateArea.open);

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
    if (await change(deleteTask(row.task_id))) deleted = row;
  }

  // Undoing is offered for a while. After that the trash still has the task.
  $effect(() => {
    if (!deleted) return;
    const timer = setTimeout(() => (deleted = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  function finish() {
    creating = false;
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
      startPrivate={filter === "Private"}
      onsaved={finish}
      onclose={() => (creating = false)}
    />
  {:else if shown && filter === "Trash"}
    <p>{t(locale, "trashIntro")}</p>
    <button class="quiet" onclick={() => choose("Mine")}>
      {t(locale, "backToTasks")}
    </button>
    {@render notice()}
    <ul>
      {#each rows as row (row.task_id)}
        <TaskRowView {row}>
          <button
            class="quiet"
            aria-label={t(locale, "restoreTask").replace(
              "{title}",
              () => row.title,
            )}
            onclick={() => change(restoreTask(row.task_id))}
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
      {#each groupRows(rows) as { group, rows: rowsOfGroup } (group)}
        <h2>{t(locale, groupLabels[group])}</h2>
        <ul>
          {#each rowsOfGroup as row (row.task_id)}
            <TaskRowView {row}>
              <button
                class="icon"
                aria-label={t(locale, "deleteTask").replace(
                  "{title}",
                  () => row.title,
                )}
                onclick={() => remove(row)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path
                    d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5"
                  />
                </svg>
              </button>
            </TaskRowView>
          {/each}
        </ul>
      {:else}
        <p class="empty">{t(locale, "noTasks")}</p>
      {/each}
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
        {t(locale, "taskDeleted").replace("{title}", () => row.title)}
      </span>
      <button class="quiet" onclick={() => change(restoreTask(row.task_id))}>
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
