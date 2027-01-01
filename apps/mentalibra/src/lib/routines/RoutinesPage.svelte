<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/lists/lists.css";
  import { fieldTime } from "#lib/tasks/tasks.ts";
  import RoutineForm from "./RoutineForm.svelte";
  import {
    declineSuggestion,
    deleteRoutine,
    editRoutine,
    restoreRoutine,
    showRoutines,
    stepsText,
    suggestionText,
    weekdaysText,
    withSuggestion,
    type ChangeRoutineOutcome,
    type RoutineFilter,
    type RoutineInput,
    type RoutineRow,
    type RoutinesSummary,
  } from "./routines.ts";
  import {
    emptyTemplate,
    newRoutine,
    routineTemplates,
    type RoutineTemplate,
  } from "./routineTemplates.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  const dayFormat = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
  let filter = $state<RoutineFilter>("Active");
  let shown = $state.raw<RoutinesSummary | null>(null);
  let failed = $state(false);
  /** Choosing what a new one begins with. */
  let choosing = $state(false);
  let opened = $state.raw<{ draft: RoutineInput; row?: RoutineRow } | null>(
    null,
  );
  /** What was just deleted, as long as it can be undone here. */
  let deleted = $state.raw<{ id: string; title: string } | null>(null);
  let problem = $state<MessageKey | null>(null);

  const title = $derived<MessageKey>(
    opened?.row
      ? "routineEdit"
      : opened || choosing
        ? "newRoutine"
        : filter === "Trash"
          ? "routineTrash"
          : "routinesTitle",
  );

  async function load(wanted: RoutineFilter) {
    try {
      const summary = await showRoutines(wanted);
      if (wanted !== filter) return; // Another one was chosen meanwhile.
      shown = summary;
      failed = false;
    } catch {
      failed = true;
    }
  }

  async function change(changing: Promise<ChangeRoutineOutcome>) {
    deleted = null;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome.kind === "Missing") problem = "routineMissing";
      else if (outcome.kind !== "Saved") problem = "routineChanged";
      await load(filter);
      return outcome.kind === "Saved";
    } catch {
      problem = "routineNotSaved";
      return false;
    }
  }

  async function remove({ routine_id: id, title }: RoutineRow) {
    opened = null;
    if (await change(deleteRoutine(id))) deleted = { id, title };
  }

  /** Whichever version is taken, the other one is gone afterwards. */
  const takeSteps = (row: RoutineRow, steps: RoutineInput["steps"]) =>
    change(editRoutine(row, { ...row.draft, steps }));

  function show(name: RoutineFilter) {
    filter = name;
    deleted = null;
    problem = null;
  }

  function begin(template: RoutineTemplate) {
    opened = { draft: newRoutine(locale, template, shown?.persons ?? []) };
    choosing = false;
  }

  const close = () => (opened = null);

  function details(row: RoutineRow): string {
    const { draft, paused_until: until } = row;
    const day = until && dayFormat.format(new Date(`${until}T00:00:00`));
    return [
      row.starts_at &&
        t(locale, "routineTimes")
          .replace("{start}", () => fieldTime(row.starts_at))
          .replace("{goal}", () => fieldTime(draft.goal_time)),
      row.other_time_zone,
      weekdaysText(locale, draft.weekdays),
      row.person_names.join(", "),
      day && t(locale, "routinePausedUntil").replace("{day}", () => day),
    ]
      .filter(Boolean)
      .join(" · ");
  }

  // Undoing is offered for a while. After that the trash still has it.
  $effect(() => {
    if (!deleted) return;
    const timer = setTimeout(() => (deleted = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  // The back button of Android closes what is open here first. The form
  // stands in the way by itself.
  $effect(() => {
    if (opened || (!choosing && filter !== "Trash")) return;
    return standInTheWay({
      hasChanges: () => false,
      close: choosing ? () => (choosing = false) : () => show("Active"),
    });
  });

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    if (opened === null) void load(filter);
  });
</script>

<PageFrame title={t(locale, title)}>
  {#if failed}
    <p role="alert">{t(locale, "routinesNotShown")}</p>
    <button onclick={() => load(filter)}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if opened}
    {@const row = opened.row}
    <RoutineForm
      persons={shown?.persons ?? []}
      draft={opened.draft}
      {row}
      onsaved={close}
      ondelete={row && (() => remove(row))}
      onclose={close}
    />
  {:else if choosing}
    <p>{t(locale, "routineTemplatesIntro")}</p>
    <ul>
      {#each [...routineTemplates, emptyTemplate] as template (template.title)}
        <li class="routine">
          <button class="open" onclick={() => begin(template)}>
            <strong>{t(locale, template.title)}</strong>
            <span>
              {template.steps.map((step) => t(locale, step.title)).join(", ")}
            </span>
          </button>
        </li>
      {/each}
    </ul>
    <button class="quiet" onclick={() => (choosing = false)}>
      {t(locale, "cancel")}
    </button>
  {:else if shown}
    {#if filter === "Trash"}
      <p>{t(locale, "routineTrashIntro")}</p>
      <button class="quiet" onclick={() => show("Active")}>
        {t(locale, "backToRoutines")}
      </button>
    {:else}
      <p>{t(locale, "routinesIntro")}</p>
      <button onclick={() => (choosing = true)}>
        {t(locale, "newRoutine")}
      </button>
    {/if}
    {#if problem}
      <p role="alert">{t(locale, problem)}</p>
    {/if}
    <ul>
      {#each shown.rows as row (row.routine_id)}
        <li class="routine">
          {#if filter === "Trash"}
            <strong>{row.title}</strong>
            <button
              class="quiet"
              aria-label={t(locale, "restoreTask").replace(
                "{title}",
                () => row.title,
              )}
              onclick={() => change(restoreRoutine(row.routine_id))}
            >
              {t(locale, "bringBack")}
            </button>
          {:else if row.is_readable}
            <button
              class="open"
              onclick={() => (opened = { draft: row.draft, row })}
            >
              <strong>{row.title}</strong>
              <span>{details(row)}</span>
            </button>
            {#if row.other_steps.length > 0}
              <div class="versions">
                <p>{t(locale, "routineTwoVersions")}</p>
                {#each [row.draft.steps, row.other_steps] as steps, index (index)}
                  <p>{stepsText(steps)}</p>
                  <button class="quiet" onclick={() => takeSteps(row, steps)}>
                    {t(
                      locale,
                      index === 0 ? "routineKeepThis" : "routineTakeThis",
                    )}
                  </button>
                {/each}
              </div>
            {/if}
            {#if row.suggestion}
              <div class="versions">
                <p>{suggestionText(locale, row.suggestion)}</p>
                <button
                  class="quiet"
                  onclick={() => (opened = { draft: withSuggestion(row), row })}
                >
                  {t(locale, "routineSeeSuggestion")}
                </button>
                <button
                  class="quiet"
                  onclick={() => change(declineSuggestion(row.routine_id))}
                >
                  {t(locale, "routineDecline")}
                </button>
              </div>
            {/if}
          {:else}
            <div class="broken">
              <strong>{row.title}</strong>
              <span>{t(locale, "routineUnreadable")}</span>
            </div>
            <button
              class="quiet"
              aria-label={t(locale, "deleteTask").replace(
                "{title}",
                () => row.title,
              )}
              onclick={() => remove(row)}
            >
              {t(locale, "routineDelete")}
            </button>
          {/if}
        </li>
      {:else}
        <li class="empty">
          {t(locale, filter === "Trash" ? "noTasks" : "noRoutines")}
        </li>
      {/each}
    </ul>
    {#if filter === "Active"}
      <button class="quiet" onclick={() => show("Trash")}>
        {t(locale, "routineTrash")}
      </button>
    {/if}
  {/if}
  {#if deleted && !opened}
    {@const routine = deleted}
    <div class="undo" role="status">
      <span>
        {t(locale, "taskDeleted").replace("{title}", () => routine.title)}
      </span>
      <button class="quiet" onclick={() => change(restoreRoutine(routine.id))}>
        {t(locale, "undo")}
      </button>
    </div>
  {/if}
</PageFrame>

<style>
  .routine {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  .routine > strong,
  .broken {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .routine strong {
    font-weight: 600;
  }

  .routine button {
    margin: 0.35rem 0;
  }

  .routine .open {
    flex: 1 1 100%;
    min-width: 0;
    padding: 0.5rem 0;
    color: inherit;
    text-align: start;
    background: transparent;
  }

  .routine span {
    display: block;
    font-weight: 400;
    font-size: 0.9em;
    opacity: 0.85;
  }

  .versions {
    flex: 1 1 100%;
    padding: 0 0 0.5rem 0.75rem;
    border-left: 3px solid var(--accent);
    margin-bottom: 0.75rem;
  }

  .versions p {
    margin: 0.5rem 0 0;
  }
</style>
