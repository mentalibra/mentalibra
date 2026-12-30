<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { noteAutostartReason } from "#lib/settings/autostart.ts";
  import {
    askForReminders,
    leadChoices,
    leadText,
  } from "#lib/settings/settings.ts";
  import { weekdayNames } from "#lib/tasks/rhythm.ts";
  import { fieldTime, typedTime, type PersonName } from "#lib/tasks/tasks.ts";
  import {
    createRoutine,
    editRoutine,
    previewRoutine,
    typedMinutes,
    type RoutineInput,
    type RoutineProblem,
    type RoutineRow,
  } from "./routines.ts";
  import RoutineSteps, { type TypedStep } from "./RoutineSteps.svelte";

  type Props = {
    persons: PersonName[];
    /** What the form begins with. */
    draft: RoutineInput;
    /** The routine to change. Without it a new one is created. */
    row?: RoutineRow;
    onsaved: () => void;
    ondelete?: () => void;
    onclose: () => void;
  };

  let { persons, draft, row, onsaved, ondelete, onclose }: Props = $props();

  const PREVIEW_MILLIS = 150;

  const locale = pickLocale(navigator.language);
  const problems: Record<RoutineProblem, MessageKey> = {
    TitleMissing: "routineTitleMissing",
    TitleTooLong: "taskTitleTooLong",
    NoWeekday: "taskNoWeekday",
    NoStep: "routineNoStep",
    TooManySteps: "routineTooManySteps",
    StepTitleMissing: "stepTitleMissing",
    MinutesOutOfRange: "stepMinutesOutOfRange",
    TooLong: "routineTooLong",
    LeadOutOfRange: "routineLeadOutOfRange",
    NoMember: "routineNoMember",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const before = $state.snapshot(draft);
  // svelte-ignore state_referenced_locally
  const edited = $state.snapshot(row);
  let title = $state(before.title);
  let goal = $state(fieldTime(before.goal_time));
  let weekdays = $state(before.weekdays);
  let steps = $state<TypedStep[]>(
    before.steps.map((step, key) => ({ ...step, key })),
  );
  let memberIds = $state(before.member_ids);
  let personIds = $state(before.person_ids);
  let lead = $state(before.lead_minutes);
  let holdsBack = $state(before.holds_back);
  let pausedUntil = $state(before.paused_until ?? "");
  let begins = $state.raw<string[]>([]);
  let problem = $state<RoutineProblem | null>(null);
  let failure = $state<
    "routineNotSaved" | "routineOutdated" | "routineMissing" | null
  >(null);
  let isGoalMissing = $state(false);
  let busy = $state(false);

  const members = $derived(persons.filter(({ is_member }) => is_member));
  const input = $derived<RoutineInput>({
    ...before,
    title,
    goal_time: typedTime(goal, before.goal_time) ?? "",
    weekdays,
    steps: steps.map(({ step_id, title, minutes, is_break }) => ({
      step_id,
      title,
      minutes: typedMinutes(minutes),
      is_break,
    })),
    member_ids: memberIds,
    person_ids: personIds,
    lead_minutes: lead,
    holds_back: holdsBack,
    paused_until: pausedUntil || null,
  });

  const written = () => JSON.stringify(input);
  const atFirst = written();
  const hasChanges = () => written() !== atFirst;

  // The times follow what is typed, without a call for every key.
  $effect(() => {
    const typed = $state.snapshot(input);
    let isCurrent = true;
    const timer = setTimeout(() => {
      const preview = typed.goal_time
        ? previewRoutine(typed)
        : Promise.reject(new Error("no goal"));
      preview
        .then((outcome) =>
          outcome.kind === "Planned"
            ? outcome.value.map((step) => fieldTime(step.begins))
            : [],
        )
        .catch(() => [])
        .then((times) => {
          if (isCurrent) begins = times;
        });
    }, PREVIEW_MILLIS);
    return () => {
      isCurrent = false;
      clearTimeout(timer);
    };
  });

  async function save() {
    if (busy) return;
    problem = null;
    failure = null;
    leaving.asked = false;
    isGoalMissing = !input.goal_time;
    if (isGoalMissing) return;
    busy = true;
    try {
      const after = $state.snapshot(input);
      const outcome = edited
        ? await editRoutine(edited, after)
        : await createRoutine(after);
      if (outcome.kind === "Invalid") problem = outcome.value;
      else if (outcome.kind === "Missing") failure = "routineMissing";
      else if (outcome.kind === "Outdated") failure = "routineOutdated";
      else {
        void askForReminders();
        noteAutostartReason();
        onsaved();
      }
    } catch {
      failure = "routineNotSaved";
    } finally {
      busy = false;
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void save();
  }

  /** What is wrong must not hide behind the tabs. */
  const show = (message: HTMLElement) =>
    message.scrollIntoView({ block: "nearest" });
</script>

{#snippet people(legend: MessageKey, choices: PersonName[], isWho: boolean)}
  <fieldset>
    <legend>{t(locale, legend)}</legend>
    <div class="choices">
      {#each choices as person (person.person_id)}
        <label>
          {#if isWho}
            <input
              type="checkbox"
              value={person.person_id}
              bind:group={memberIds}
            />
          {:else}
            <input
              type="checkbox"
              value={person.person_id}
              bind:group={personIds}
            />
          {/if}
          <span>
            {person.name}{person.is_me ? ` (${t(locale, "me")})` : ""}
          </span>
        </label>
      {/each}
    </div>
  </fieldset>
{/snippet}

<form
  novalidate
  onsubmit={submit}
  oninput={() => {
    leaving.asked = false;
    problem = null;
    isGoalMissing = false;
  }}
>
  <Field
    label={t(locale, "routineName")}
    problem={problem === "TitleMissing"
      ? t(locale, problems[problem])
      : undefined}
    bind:value={title}
    autocomplete="off"
  />
  <Field
    label={t(locale, "routineGoal")}
    problem={isGoalMissing ? t(locale, "routineGoalMissing") : undefined}
    bind:value={goal}
    type="time"
  />
  {#if edited?.other_time_zone}
    {@const zone = edited.other_time_zone}
    <p class="hint">
      {t(locale, "routineTimeZone").replace("{zone}", () => zone)}
    </p>
  {/if}
  <RoutineSteps bind:steps {begins} />
  <fieldset>
    <legend>{t(locale, "routineDays")}</legend>
    <div class="choices">
      {#each weekdayNames(locale, "short") as { day, name } (day)}
        <label>
          <input type="checkbox" value={day} bind:group={weekdays} />
          <span>{name}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  {@render people("routineMembers", members, true)}
  {@render people("taskPersons", persons, false)}
  <label class="lead">
    <span>{t(locale, "routineLead")}</span>
    <select bind:value={lead}>
      {#each leadChoices(before.lead_minutes) as minutes (minutes)}
        <option value={minutes}>
          {minutes === 0
            ? t(locale, "routineLeadNone")
            : leadText(locale, minutes)}
        </option>
      {/each}
    </select>
  </label>
  <p class="hint">{t(locale, "routineLeadHint")}</p>
  <label class="choice">
    <input type="checkbox" bind:checked={holdsBack} />
    <span>
      {t(locale, "routineHoldsBack")}
      <small>{t(locale, "routineHoldsBackHint")}</small>
    </span>
  </label>
  <Field
    label={t(locale, "routinePause")}
    bind:value={pausedUntil}
    type="date"
  />
  {#if problem && problem !== "TitleMissing"}
    <p role="alert" class="message" {@attach show}>
      {t(locale, problems[problem])}
    </p>
  {/if}
  {#if failure}
    <p role="alert" class="message" {@attach show}>{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  {#if failure === null || failure === "routineNotSaved"}
    <button disabled={busy}>
      {t(locale, failure ? "tryAgain" : "save")}
    </button>
  {/if}
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
  {#if ondelete}
    <button type="button" class="quiet" disabled={busy} onclick={ondelete}>
      {t(locale, "routineDelete")}
    </button>
  {/if}
</form>

<style>
  fieldset {
    margin: 1.5rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    font-weight: 600;
    padding: 0;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1.25rem;
  }

  .choices label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--touch-size);
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
    margin-top: 1rem;
  }

  .choice small {
    display: block;
  }

  .choice input,
  .choices input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  .lead {
    display: block;
    margin-top: 1.25rem;
    font-weight: 600;
  }

  select {
    display: block;
    width: 100%;
    min-height: var(--touch-size);
    margin-top: 0.4rem;
    font: inherit;
    font-weight: 400;
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
    color: inherit;
    background: var(--ground);
  }

  .hint {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }

  .message {
    scroll-margin-bottom: 7rem;
  }
</style>
