<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { noteAutostartReason } from "#lib/settings/autostart.ts";
  import { askForReminders } from "#lib/settings/settings.ts";
  import {
    listOnce,
    ownerText,
    showResponsibilities,
    type ResponsibilityRow,
  } from "#lib/responsibilities/responsibilities.ts";
  import AssigneeSelect from "./AssigneeSelect.svelte";
  import { firstDate, isPossibleEvery, rhythmText } from "./rhythm.ts";
  import { adSteps, toAfter, toAfterFields } from "./nextSteps.ts";
  import AfterDoneFields from "./AfterDoneFields.svelte";
  import RhythmFields from "./RhythmFields.svelte";
  import SeasonFields from "./SeasonFields.svelte";
  import {
    createTask,
    editTask,
    fieldTime,
    findAsked,
    typedTime,
    type CreateTaskOutcome,
    type PersonName,
    type TaskInput,
    type TaskProblem,
    type TaskRow,
  } from "./tasks.ts";

  type CreateOutcome =
    CreateTaskOutcome | { kind: "Missing" } | { kind: "TaskElsewhere" };

  type Props = {
    persons: PersonName[];
    /** What the form begins with. */
    draft: TaskInput;
    /** The task to change. Without it a new one is created. */
    row?: TaskRow;
    /** Creates the task in another way, where the draft says it can be seen. */
    create?: (input: TaskInput) => Promise<CreateOutcome>;
    onsaved: () => void;
    onclose: () => void;
  };

  let { persons, draft, row, create, onsaved, onclose }: Props = $props();

  const responsibilitySelect = $props.id();
  const notesId = `${responsibilitySelect}-notes`;
  const locale = pickLocale(navigator.language);
  const problems: Record<TaskProblem, MessageKey> = {
    TitleMissing: "taskTitleMissing",
    TitleTooLong: "taskTitleTooLong",
    NotesTooLong: "taskNotesTooLong",
    CannotAsk: "taskCannotAsk",
    AssignedToSomeoneElse: "taskAssignedToSomeoneElse",
    DateUnreadable: "taskDateUnreadable",
    NoWeekday: "taskNoWeekday",
    EveryOutOfRange: "taskEveryOutOfRange",
    DateOutOfRange: "taskDateOutOfRange",
    TooManySteps: "taskTooManySteps",
    StepTitleUnusable: "taskStepTitleUnusable",
    StepDaysOutOfRange: "taskStepDaysOutOfRange",
    SizeLabelUnusable: "sizeLabelMissing",
    SizeQuestionPrivate: "taskSizeQuestionPrivate",
    FollowsAnother: "taskFollowsAnother",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const before = $state.snapshot(draft);
  // svelte-ignore state_referenced_locally
  const edited = $state.snapshot(row);
  let title = $state(before.title);
  let notes = $state(before.notes);
  let date = $state(before.due?.date ?? "");
  let time = $state(fieldTime(before.due?.time));
  let rhythm = $state(before.due?.rhythm ?? null);
  let isForSeason = $state(false);
  /** Empty if it belongs to none. */
  let responsibilityId = $state(before.responsibility_id ?? "");
  /** What was chosen before the last change. */
  let formerId = before.responsibility_id ?? "";
  let responsibilities = $state.raw<ResponsibilityRow[]>([]);
  let assignee = $state(before.assignee ?? "");
  let personIds = $state(before.person_ids);
  let nextSteps = $state(toAfterFields(before.question, before.next_steps));
  let isPlanning = $state(
    before.question !== null || before.next_steps.length > 0,
  );
  let isPrivate = $state(before.visibility === "Private");
  let problem = $state<TaskProblem | null>(null);
  let failure = $state<
    "taskNotSaved" | "taskOutdated" | "taskElsewhere" | null
  >(null);
  let needsPin = $state(false);
  let busy = $state(false);

  /** An empty or odd number becomes one that is refused. */
  const typedRhythm = $derived(
    rhythm && {
      ...rhythm,
      every: isPossibleEvery(rhythm.every) ? rhythm.every : 0,
    },
  );
  /** The member who does what belongs to it. */
  function findDoer(id: string): string | null {
    const row = responsibilities.find((row) => row.responsibility_id === id);
    const doing = row?.doing;
    const members = persons.filter((person) => person.is_member);
    const member = members.find((person) =>
      doing?.kind === "Other"
        ? person.name === doing.value
        : doing?.kind === "Me" && person.is_me,
    );
    return member?.person_id ?? null;
  }

  const input = $derived<TaskInput>({
    title,
    visibility: isPrivate ? "Private" : "Shared",
    responsibility_id: isPrivate ? null : responsibilityId || null,
    // Then whoever does what belongs to it takes care of the task.
    assignee: isPrivate || !responsibilityId ? assignee || null : null,
    notes,
    person_ids: personIds,
    due: date
      ? {
          date,
          time: typedTime(time, before.due?.time),
          rhythm: typedRhythm,
        }
      : null,
    ...toAfter(nextSteps),
  });
  const followed = $derived(
    responsibilities.find((row) => row.responsibility_id === responsibilityId),
  );
  const asked = $derived.by(() => {
    if (input.responsibility_id) return undefined;
    const { responsibility_id: id } = before;
    const owner = id ? findDoer(id) : before.assignee;
    return findAsked(persons, owner, input.assignee);
  });
  const isTitleProblem = $derived(problem?.startsWith("Title"));
  const isSameRhythm = $derived(
    JSON.stringify(before.due?.rhythm ?? null) === JSON.stringify(typedRhythm),
  );
  const rhythmHint = $derived.by(() => {
    if (!date || !typedRhythm?.every) return null;
    const { unit, weekdays } = typedRhythm;
    if (unit === "Weeks" && weekdays.length === 0) return null;
    const text = rhythmText(locale, typedRhythm);
    if (edited && isSameRhythm) {
      const isMoved = date !== before.due?.date;
      return isMoved ? `${text}. ${t(locale, "onlyThisOneMoves")}` : text;
    }
    const first = new Date(`${firstDate(date, typedRhythm)}T00:00:00`);
    const day = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
    return t(locale, "rhythmFrom")
      .replace("{rhythm}", () => text)
      .replace("{day}", () => day.format(first));
  });
  const moveHint = $derived<MessageKey | null>(
    !edited || edited.is_private === isPrivate
      ? null
      : isPrivate
        ? "taskBecomesPrivate"
        : "taskBecomesShared",
  );

  const written = () => JSON.stringify(input);
  const atFirst = written();
  const hasChanges = () => written() !== atFirst;

  $effect(() => {
    // Without them, the task keeps what it belongs to.
    showResponsibilities("Active")
      .then(({ groups }) => (responsibilities = listOnce(groups)))
      .catch(() => {});
  });

  /** Without the responsibility it stays with whoever does it now. */
  function keepAssignee() {
    if (!responsibilityId) assignee = findDoer(formerId) ?? "";
    formerId = responsibilityId;
  }

  /** A season comes every year, unless it was already said how often. */
  function planForSeason(suggested: string) {
    date = suggested;
    rhythm ??= { every: 1, unit: "Years", weekdays: [] };
  }

  function planAd() {
    title ||= t(locale, "nextAdTitle");
    nextSteps.done = adSteps(locale);
  }

  async function save() {
    if (busy) return;
    busy = true;
    problem = null;
    failure = null;
    needsPin = false;
    leaving.asked = false;
    try {
      const after = $state.snapshot(input);
      const outcome = edited
        ? await editTask(edited, before, after)
        : await (create ?? createTask)(after);
      if (outcome.kind === "Invalid") problem = outcome.value;
      else if (outcome.kind === "PrivateAreaLocked") needsPin = true;
      else if (
        outcome.kind === "Missing" ||
        outcome.kind === "ResponsibilityMissing"
      )
        failure = "taskOutdated";
      else if (outcome.kind === "TaskElsewhere") failure = "taskElsewhere";
      else {
        if (after.due?.time) {
          void askForReminders();
          noteAutostartReason();
        }
        onsaved();
      }
    } catch {
      failure = "taskNotSaved";
    } finally {
      busy = false;
    }
  }

  /** The PIN must not hide behind the tabs. */
  const show = (question: HTMLElement) =>
    question.scrollIntoView({ block: "nearest" });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void save();
  }
</script>

<form
  novalidate
  onsubmit={submit}
  oninput={() => {
    leaving.asked = false;
    needsPin = false;
    problem = null;
  }}
>
  <Field
    label={t(locale, "taskTitle")}
    problem={problem && isTitleProblem
      ? t(locale, problems[problem])
      : undefined}
    bind:value={title}
    autocomplete="off"
  />
  {#if edited?.has_unreadable_due}
    <p>{t(locale, "unreadableDue")}</p>
  {/if}
  <div class="due">
    <Field label={t(locale, "taskDate")} bind:value={date} type="date" />
    {#if date}
      <Field label={t(locale, "taskTime")} bind:value={time} type="time" />
    {/if}
  </div>
  {#if isForSeason}
    <SeasonFields onsuggest={planForSeason} />
  {:else}
    <button type="button" class="quiet" onclick={() => (isForSeason = true)}>
      {t(locale, "seasonOpen")}
    </button>
  {/if}
  {#if date}
    <RhythmFields {date} bind:value={rhythm} />
    {#if rhythmHint}
      <p class="hint">{rhythmHint}</p>
    {/if}
  {/if}
  {#if !create && !edited?.follows_task}
    <label class="choice">
      <input type="checkbox" bind:checked={isPrivate} />
      <span>
        {t(locale, "taskPrivate")}
        <small>{t(locale, "taskPrivateHint")}</small>
      </span>
    </label>
  {/if}
  {#if moveHint}
    <p class="hint">{t(locale, moveHint)}</p>
  {/if}
  {#if !isPrivate}
    {#if responsibilities.length > 0}
      <div class="responsibility">
        <label for={responsibilitySelect}>
          {t(locale, "taskResponsibility")}
        </label>
        <select
          id={responsibilitySelect}
          bind:value={responsibilityId}
          onchange={keepAssignee}
        >
          <option value="">{t(locale, "noResponsibility")}</option>
          {#each responsibilities as row (row.responsibility_id)}
            <option value={row.responsibility_id}>{row.title}</option>
          {/each}
        </select>
      </div>
    {/if}
    {#if followed}
      {@const owner = ownerText(locale, "Doing", followed.doing)}
      <p class="hint">
        {t(locale, "taskFollows").replace("{owner}", () => owner)}
      </p>
    {:else if !responsibilityId}
      <AssigneeSelect {persons} bind:value={assignee} />
    {/if}
    {#if asked}
      <p class="hint">
        {t(locale, "handOverAsksFirst").replace("{name}", () => asked.name)}
      </p>
    {/if}
  {/if}
  {#if isPlanning}
    <fieldset>
      <legend>{t(locale, "nextTitle")}</legend>
      <p class="hint">{t(locale, "nextHint")}</p>
      {#if !nextSteps.asks && nextSteps.done.tasks.length === 0}
        <button type="button" class="quiet" onclick={planAd}>
          {t(locale, "nextAd")}
        </button>
      {/if}
      <AfterDoneFields
        bind:value={nextSteps}
        {persons}
        endings={edited?.follows_task ? ["EndSeries", "EndGroup"] : []}
        levels={2}
      />
    </fieldset>
  {:else}
    <button type="button" class="quiet" onclick={() => (isPlanning = true)}>
      {t(locale, "nextOpen")}
    </button>
  {/if}
  <div class="notes">
    <label for={notesId}>{t(locale, "taskNotesField")}</label>
    <textarea id={notesId} rows="4" bind:value={notes}></textarea>
  </div>
  <fieldset>
    <legend>{t(locale, "taskPersons")}</legend>
    {#each persons as person (person.person_id)}
      <label class="choice">
        <input
          type="checkbox"
          value={person.person_id}
          bind:group={personIds}
        />
        <span>{person.name}</span>
      </label>
    {/each}
  </fieldset>
  {#if problem && !isTitleProblem}
    <p role="alert">{t(locale, problems[problem])}</p>
  {/if}
  {#if failure}
    <p role="alert">{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  {#if !needsPin && (failure === null || failure === "taskNotSaved")}
    <button disabled={busy}>
      {t(locale, failure ? "tryAgain" : "save")}
    </button>
  {/if}
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>
{#if needsPin}
  <div class="pin" {@attach show}>
    <p role="alert">{t(locale, "taskNeedsPin")}</p>
    <PrivatePinForm onopen={save} />
  </div>
{/if}

<style>
  .pin {
    scroll-margin-bottom: 7rem;
  }

  .due {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1rem;
  }

  .due > :global(*) {
    flex: 1 1 9rem;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
  }

  form > .choice {
    margin-top: 1rem;
  }

  .choice input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  .responsibility,
  .notes {
    margin-top: 1rem;
  }

  .responsibility label,
  .notes label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
  }

  textarea {
    resize: vertical;
  }

  select,
  textarea {
    width: 100%;
    box-sizing: border-box;
    min-height: var(--touch-size);
    font: inherit;
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
    color: inherit;
    background: var(--ground);
  }

  .hint {
    margin-top: 0.75rem;
    font-size: 0.9em;
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.8;
  }

  legend {
    font-weight: 600;
    margin-bottom: 0.4rem;
    padding: 0;
  }

  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
  }
</style>
