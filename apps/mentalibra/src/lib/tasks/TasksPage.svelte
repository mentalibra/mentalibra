<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t } from "#lib/i18n.ts";
  import TaskForm from "./TaskForm.svelte";
  import {
    dueText,
    filterLabels,
    groupLabels,
    groupRows,
    showTasks,
    taskFilters,
    type TaskFilter,
    type TasksSummary,
  } from "./tasks.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let filter = $state<TaskFilter>("Mine");
  let shown = $state<TasksSummary | null>(null);
  let failed = $state(false);
  let creating = $state(false);

  const groups = $derived(groupRows(shown?.rows ?? [], privateArea.open));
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

<PageFrame title={t(locale, creating ? "newTask" : "tasksTitle")}>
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
  {:else if shown}
    <div class="filters" role="group" aria-label={t(locale, "taskFilters")}>
      {#each taskFilters as name (name)}
        <button
          class="quiet"
          aria-pressed={filter === name}
          onclick={() => (filter = name)}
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
      {#each groups as { group, rows } (group)}
        <h2>{t(locale, groupLabels[group])}</h2>
        <ul>
          {#each rows as row (row.task_id)}
            <li>
              <strong>{row.title}</strong>
              <span>
                {[
                  dueText(locale, row, new Date()),
                  row.is_private
                    ? t(locale, "privateMark")
                    : (row.assignee_name ?? t(locale, "nobodyYet")),
                  row.person_names.length > 0 &&
                    t(locale, "taskFor").replace("{names}", () =>
                      row.person_names.join(", "),
                    ),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              {#if row.has_unreadable_due}
                <span>{t(locale, "unreadableDue")}</span>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="empty">{t(locale, "noTasks")}</p>
      {/each}
      {#if !privateArea.open}
        <p class="hint">{t(locale, "privateTasksLocked")}</p>
      {/if}
    {/if}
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

  li {
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  strong {
    font-weight: 600;
  }

  li span {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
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
