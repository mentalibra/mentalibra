<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { noteAutostartReason } from "#lib/settings/autostart.ts";
  import { askForReminders } from "#lib/settings/settings.ts";
  import { firstDate, isPossibleEvery, rhythmText } from "#lib/tasks/rhythm.ts";
  import RhythmFields from "#lib/tasks/RhythmFields.svelte";
  import { fieldTime, typedTime, type PersonName } from "#lib/tasks/tasks.ts";
  import BusyReasonSelect from "./BusyReasonSelect.svelte";
  import ScopeChoice from "./ScopeChoice.svelte";
  import {
    createEvent,
    draftOfDay,
    draftOfRest,
    editEvent,
    editEventDay,
    editEventRest,
    eventVisibilities,
    dayKeyOf,
    formatDay,
    hasSingleDays,
    moveEnd,
    placeOf,
    shiftDate,
    startOf,
    visibilityLabels,
    type EventInput,
    type EventProblem,
    type EventScope,
    type EventSummary,
    type EventTime,
  } from "./calendar.ts";

  type Props = {
    persons: PersonName[];
    /** What the form begins with. */
    draft: EventInput;
    /** The event to change. Without it a new one is created. */
    event?: EventSummary;
    /** Of this device. */
    timeZone: string;
    onsaved: (isBlockMissing: boolean) => void;
    onclose: () => void;
  };

  let { persons, draft, event, timeZone, onsaved, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  const problems: Record<EventProblem, MessageKey> = {
    TitleMissing: "taskTitleMissing",
    TitleTooLong: "taskTitleTooLong",
    PlaceTooLong: "eventPlaceTooLong",
    EndBeforeStart: "eventEndBeforeStart",
    NoWeekday: "taskNoWeekday",
    EveryOutOfRange: "taskEveryOutOfRange",
    LastDateBeforeStart: "eventLastDateBeforeStart",
    SeriesGoesOn: "eventSeriesGoesOn",
    TooLongToRepeat: "eventTooLongToRepeat",
    DateOutOfRange: "taskDateOutOfRange",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const whole = $state.snapshot(draft);
  // svelte-ignore state_referenced_locally
  const edited = $state.snapshot(event);
  const day = edited && hasSingleDays(edited) ? draftOfDay(edited) : null;
  const before = day ?? whole;
  const timed = before.time.kind === "Timed" ? before.time : null;
  const days =
    before.time.kind === "Timed"
      ? { start: before.time.start, end: before.time.end }
      : { start: before.time.first_day, end: before.time.last_day };
  // svelte-ignore state_referenced_locally
  const zone = timed?.time_zone ?? timeZone;

  /** Whoever changes only this day cannot change the past by accident. */
  let scope = $state<EventScope>(day ? "OnlyThis" : "All");
  const isSingleDay = $derived(scope === "OnlyThis");
  const isAll = $derived(scope === "All");
  let title = $state(before.title);
  let place = $state(before.place ?? "");
  let isWholeDay = $state(!timed);
  let start = $state(days.start);
  let end = $state(days.end);
  let startTime = $state(fieldTime(timed?.start_time ?? "09:00"));
  let endTime = $state(fieldTime(timed?.end_time ?? "10:00"));
  let rhythm = $state(whole.rhythm?.rhythm ?? null);
  let lastDate = $state(whole.rhythm?.last_date ?? "");
  let personIds = $state(before.person_ids);
  let visibility = $state(before.visibility);
  let busyReason = $state.raw(before.busy_reason);
  let problem = $state<EventProblem | null>(null);
  let failure = $state<
    "taskNotSaved" | "eventOutdated" | "eventTimeMissing" | null
  >(null);
  let needsPin = $state(false);
  let busy = $state(false);

  const input = $derived.by<EventInput>(() => {
    const time: EventTime = isWholeDay
      ? { kind: "AllDay", first_day: start, last_day: end }
      : {
          kind: "Timed",
          start,
          start_time: typedTime(startTime, timed?.start_time) ?? "",
          end,
          end_time: typedTime(endTime, timed?.end_time) ?? "",
          time_zone: zone,
        };
    // An empty or odd number becomes one that is refused.
    const every = rhythm && isPossibleEvery(rhythm.every) ? rhythm.every : 0;
    return {
      title,
      place: place || null,
      time,
      rhythm:
        rhythm && !isSingleDay
          ? { rhythm: { ...rhythm, every }, last_date: lastDate || null }
          : null,
      person_ids: personIds,
      visibility: isAll ? visibility : before.visibility,
      busy_reason: isAll ? busyReason : before.busy_reason,
    };
  });
  const isTitleProblem = $derived(problem?.startsWith("Title"));
  const rhythmHint = $derived.by(() => {
    const typed = input.rhythm?.rhythm;
    if (!start || !typed?.every) return null;
    if (typed.unit === "Weeks" && typed.weekdays.length === 0) return null;
    const first = firstDate(start, typed);
    return t(locale, "rhythmFrom")
      .replace("{rhythm}", () => rhythmText(locale, typed))
      .replace("{day}", () =>
        formatDay(locale, first, { dateStyle: "medium" }),
      );
  });
  const showsTimeZone = $derived(!isWholeDay && zone !== timeZone);

  /** The end moves along, so that the event lasts as long as before. */
  function changeStart(change: () => void) {
    const wholeDay = { startTime: "00:00", endTime: "00:00" };
    const times = isWholeDay ? wholeDay : { startTime, endTime };
    const old = { date: start, time: times.startTime };
    const oldEnd = { date: end, time: times.endTime };
    change();
    const time = isWholeDay ? times.startTime : startTime;
    const moved = moveEnd(old, oldEnd, { date: start, time });
    end = moved.date;
    if (!isWholeDay) endTime = fieldTime(moved.time);
  }

  /** Whatever was typed stays, but the dates go along with the choice. */
  function chooseScope(chosen: EventScope) {
    if (chosen === scope) return;
    const dates = [startOf(before.time), startOf(whole.time)] as const;
    // Both others are about the day that was tapped.
    if (chosen === "All" || isAll) {
      const [from, to] = isAll ? [dates[1], dates[0]] : dates;
      start = shiftDate(start, from, to);
      end = shiftDate(end, from, to);
    }
    scope = chosen;
  }

  function change(event: EventSummary, after: EventInput) {
    if (isAll) return editEvent(event.key, whole, after);
    const key = dayKeyOf(event);
    return isSingleDay
      ? editEventDay(key, before, after)
      : editEventRest(key, draftOfRest(event), after);
  }

  const written = () => JSON.stringify([scope, input]);
  const atFirst = written();
  const hasChanges = () => written() !== atFirst;

  async function save() {
    if (busy) return;
    problem = null;
    failure = null;
    needsPin = false;
    leaving.asked = false;
    const isTimeMissing = !isWholeDay && !(startTime && endTime);
    if (!start || !end || isTimeMissing) {
      failure = "eventTimeMissing";
      return;
    }
    busy = true;
    try {
      const after = $state.snapshot(input);
      const outcome = edited
        ? await change(edited, after)
        : await createEvent(after);
      if (outcome.kind === "Invalid") problem = outcome.value;
      else if (outcome.kind === "PrivateAreaLocked") needsPin = true;
      else if (outcome.kind === "Missing") failure = "eventOutdated";
      else {
        if (!isWholeDay) {
          void askForReminders();
          noteAutostartReason();
        }
        onsaved(outcome.kind === "BlockMissing");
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
    if (failure === "eventTimeMissing") failure = null;
  }}
>
  {#if day && edited}
    <ScopeChoice
      question="scopeOfEdit"
      event={edited}
      bind:value={() => scope, chooseScope}
    />
  {/if}
  {#if edited && whole.rhythm && !isSingleDay}
    <p>{t(locale, isAll ? "eventAllDaysChange" : "eventRestChanges")}</p>
    <p class="hint">{t(locale, "eventChangedDaysStay")}</p>
  {/if}
  <Field
    label={t(locale, "eventTitle")}
    problem={problem && isTitleProblem
      ? t(locale, problems[problem])
      : undefined}
    bind:value={title}
    autocomplete="off"
  />
  <Field
    label={t(locale, "eventPlace")}
    problem={problem === "PlaceTooLong"
      ? t(locale, problems[problem])
      : undefined}
    bind:value={place}
    autocomplete="off"
  />
  <label class="choice">
    <input type="checkbox" bind:checked={isWholeDay} />
    <span>{t(locale, "eventWholeDay")}</span>
  </label>
  <div class="moment">
    <Field
      label={t(locale, "eventStart")}
      type="date"
      bind:value={() => start, (date) => changeStart(() => (start = date))}
    />
    {#if !isWholeDay}
      <Field
        label={t(locale, "eventStartTime")}
        type="time"
        bind:value={
          () => startTime, (time) => changeStart(() => (startTime = time))
        }
      />
    {/if}
  </div>
  <div class="moment">
    <Field label={t(locale, "eventEnd")} type="date" bind:value={end} />
    {#if !isWholeDay}
      <Field
        label={t(locale, "eventEndTime")}
        type="time"
        bind:value={endTime}
      />
    {/if}
  </div>
  {#if showsTimeZone}
    <p class="hint">
      {t(locale, "eventTimeZone").replace("{place}", () => placeOf(zone))}
    </p>
  {/if}
  {#if start && !isSingleDay}
    <RhythmFields date={start} bind:value={rhythm} />
    {#if rhythm}
      <Field
        label={t(locale, "eventLastDate")}
        type="date"
        bind:value={lastDate}
      />
    {/if}
    {#if rhythmHint}
      <p class="hint">{rhythmHint}</p>
    {/if}
  {/if}
  {#if isAll}
    <fieldset>
      <legend>{t(locale, "eventVisibility")}</legend>
      {#each eventVisibilities as name (name)}
        {@const [label, hint] = visibilityLabels[name]}
        <label class="choice">
          <input type="radio" value={name} bind:group={visibility} />
          <span>
            {t(locale, label)}
            <small>{t(locale, hint)}</small>
          </span>
        </label>
      {/each}
    </fieldset>
    {#if visibility === "BusyOnly"}
      <BusyReasonSelect bind:value={busyReason} />
    {/if}
    {#if visibility === "BusyOnly" && rhythm && showsTimeZone}
      <p class="hint">
        {t(locale, "eventRevealsTimeZone").replace("{place}", () =>
          placeOf(zone),
        )}
      </p>
    {/if}
    {#if edited && before.visibility === "Shared" && visibility !== "Shared"}
      <p class="hint">{t(locale, "eventWasShared")}</p>
    {/if}
  {/if}
  <fieldset>
    <legend>{t(locale, "eventPersons")}</legend>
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
  {#if problem && !isTitleProblem && problem !== "PlaceTooLong"}
    <p role="alert">{t(locale, problems[problem])}</p>
  {/if}
  {#if failure}
    <p role="alert">{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  {#if !needsPin && failure !== "eventOutdated"}
    <button disabled={busy}>
      {t(locale, failure === "taskNotSaved" ? "tryAgain" : "save")}
    </button>
  {/if}
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>
{#if needsPin}
  <div class="pin" {@attach show}>
    <p role="alert">{t(locale, "eventNeedsPin")}</p>
    <PrivatePinForm onopen={save} />
  </div>
{/if}

<style>
  .pin {
    scroll-margin-bottom: 7rem;
  }

  .moment {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1rem;
  }

  .moment > :global(*) {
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
