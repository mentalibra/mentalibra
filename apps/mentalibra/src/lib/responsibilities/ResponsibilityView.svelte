<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import DoneButton from "#lib/tasks/DoneButton.svelte";
  import TaskForm from "#lib/tasks/TaskForm.svelte";
  import TaskRowView from "#lib/tasks/TaskRowView.svelte";
  import {
    completeTask,
    isQuestion,
    newDraft,
    rowKey,
    type PersonName,
    type TaskRow,
  } from "#lib/tasks/tasks.ts";
  import HandOverForm from "./HandOverForm.svelte";
  import ReliefForm from "./ReliefForm.svelte";
  import OfferView from "./OfferView.svelte";
  import ResponsibilityForm from "./ResponsibilityForm.svelte";
  import {
    ownersText,
    showResponsibility,
    type ResponsibilityDetails,
    type ResponsibilityRow,
  } from "./responsibilities.ts";

  type Props = {
    household: HouseholdSummary;
    persons: PersonName[];
    responsibilityId: string;
    ondelete: (row: ResponsibilityRow) => void;
    onclose: () => void;
  };

  let { household, persons, responsibilityId, ondelete, onclose }: Props =
    $props();

  const locale = pickLocale(navigator.language);
  let details = $state.raw<ResponsibilityDetails | null>(null);
  let opened = $state<"edit" | "handOver" | "task" | "delete" | null>(null);
  let problem = $state<MessageKey | null>(null);
  let failed = $state(false);

  let loads = 0;

  async function load() {
    const number = ++loads;
    try {
      const outcome = await showResponsibility(responsibilityId);
      if (number !== loads) return; // It was read again meanwhile.
      details = outcome.kind === "Found" ? outcome.value : null;
      if (outcome.kind === "Missing") problem = "responsibilityMissing";
      failed = false;
    } catch {
      if (number === loads) failed = true;
    }
  }

  async function complete(row: TaskRow) {
    problem = null;
    try {
      const outcome = await completeTask(row);
      await load();
      if (outcome === "Missing") problem = "taskMissing";
    } catch {
      problem = "taskNotSaved";
    }
  }

  function remove(row: ResponsibilityRow) {
    if (row.open_task_count > 0 && opened !== "delete") opened = "delete";
    else ondelete(row);
  }

  function finish() {
    opened = null;
    void load();
  }

  // The back button of Android. The forms stand in the way by themselves.
  $effect(() => {
    if (opened === "edit" || opened === "task") return;
    return standInTheWay({ hasChanges: () => false, close: onclose });
  });

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });
</script>

{#if failed}
  <p role="alert">{t(locale, "responsibilitiesNotShown")}</p>
  <button onclick={load}>{t(locale, "tryAgain")}</button>
{/if}
{#if details && opened === "edit"}
  <ResponsibilityForm
    {persons}
    askableIds={[]}
    draft={details.draft}
    {responsibilityId}
    onsaved={finish}
    onclose={finish}
  />
{:else if details && opened === "task"}
  <TaskForm
    {persons}
    draft={{
      ...newDraft(persons, "Shared"),
      responsibility_id: responsibilityId,
      person_ids: details.draft.person_ids,
    }}
    onsaved={finish}
    onclose={finish}
  />
{:else}
  <button class="quiet" onclick={onclose}>
    {t(locale, "backToResponsibilities")}
  </button>
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#if details}
    {@const { row, draft, tasks, hand_overs: choices } = details}
    <h2>{row.title}</h2>
    {#if row.has_conflict}
      <p role="status">{t(locale, "responsibilityConflict")}</p>
    {/if}
    <p>{ownersText(locale, row)}</p>
    {#if row.person_names.length > 0}
      {@const names = row.person_names.join(", ")}
      <p>{t(locale, "taskFor").replace("{names}", () => names)}</p>
    {/if}
    {#if row.offer}
      {#key row.offer.offer_id}
        <OfferView {row} offer={row.offer} onchanged={load} />
      {/key}
    {/if}
    {#if row.has_later_offer}
      <p>{t(locale, "offerLater")}</p>
    {/if}
    {#if opened === "handOver" && choices.length > 0}
      <HandOverForm
        {row}
        {choices}
        onchanged={load}
        onclose={() => (opened = null)}
      />
    {:else if choices.length > 0}
      <button class="quiet" onclick={() => (opened = "handOver")}>
        {t(locale, "handOver")}
      </button>
    {/if}
    {#if details.relief && opened !== "handOver"}
      <ReliefForm {responsibilityId} relief={details.relief} onchanged={load} />
    {/if}
    {#if draft.knowledge}
      <h2>{t(locale, "knowledgeTitle")}</h2>
      <p class="knowledge">{draft.knowledge}</p>
    {/if}
    <h2>{t(locale, "responsibilityTasks")}</h2>
    <ul>
      {#each tasks as task (rowKey(task))}
        <TaskRowView row={task} onanswered={load}>
          {#snippet before()}
            {#if !task.has_unreadable_due && !isQuestion(task)}
              <DoneButton
                title={task.title}
                isDone={false}
                onclick={() => complete(task)}
              />
            {/if}
          {/snippet}
        </TaskRowView>
      {:else}
        <li class="empty">{t(locale, "noTasks")}</li>
      {/each}
    </ul>
    <button onclick={() => (opened = "task")}>{t(locale, "newTask")}</button>
    <button class="quiet" onclick={() => (opened = "edit")}>
      {t(locale, "edit")}
    </button>
    {#if opened === "delete"}
      <p role="alert">
        {t(locale, "responsibilityDeleteTasks").replace("{count}", () =>
          String(row.open_task_count),
        )}
      </p>
    {/if}
    <button class="quiet" onclick={() => remove(row)}>
      {t(locale, "routineDelete")}
    </button>
    {#if opened === "delete"}
      <button class="quiet" onclick={() => (opened = null)}>
        {t(locale, "cancel")}
      </button>
    {/if}
  {/if}
{/if}

<style>
  .knowledge {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
