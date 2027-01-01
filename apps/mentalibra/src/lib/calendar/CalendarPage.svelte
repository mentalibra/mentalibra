<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/lists/lists.css";
  import {
    calendarViews,
    dayKeyOf,
    dayToBegin,
    deleteEvent,
    deleteEventDay,
    deleteEventRest,
    formatDay,
    hasSingleDays,
    hoursOf,
    newEvent,
    noticesOf,
    periodName,
    restoreEvent,
    restoreEventDay,
    restoreEventRest,
    showCalendar,
    showDeletedEvents,
    startOf,
    titleOf,
    turnPage,
    type CalendarDay,
    type CalendarRow,
    type CalendarSummary,
    type CalendarView,
    type ChangeEventOutcome,
    type DeleteRestOutcome,
    type EditEventOutcome,
    type EventInput,
    type EventScope,
    type EventSummary,
    type SeriesRemoval,
  } from "./calendar.ts";
  import BusyView from "./BusyView.svelte";
  import EventForm from "./EventForm.svelte";
  import EventView from "./EventView.svelte";
  import MonthView from "./MonthView.svelte";
  import ScopeChoice from "./ScopeChoice.svelte";

  type Props = { household: HouseholdSummary };

  let { household }: Props = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  let view = $state<CalendarView>("Week");
  /** Today, whenever that is, until somebody turns the page. */
  let date = $state<string | null>(null);
  let shown = $state<CalendarSummary | null>(null);
  let trash = $state<EventSummary[] | null>(null);
  let failed = $state(false);
  let creating = $state<EventInput | null>(null);
  let editing = $state<EventSummary | null>(null);
  /** What was just deleted, as long as it can be undone here. */
  let deleted = $state<{
    event: EventSummary;
    scope: EventScope;
    /** Of this day and all that follow. */
    removal?: SeriesRemoval;
  } | null>(null);
  /** What is to be deleted and under which date it was tapped, until it is
   * clear whether that is one day or all. */
  let deleting = $state.raw<{ event: EventSummary; date: string } | null>(null);
  let scope = $state<EventScope>("OnlyThis");
  let problem = $state<MessageKey | null>(null);

  const title = $derived<MessageKey>(
    creating
      ? "newEvent"
      : editing
        ? "editEvent"
        : trash
          ? "eventTrash"
          : "calendarTitle",
  );
  const days = $derived(
    (shown?.days ?? []).map((day) => ({
      ...day,
      rows: day.rows.filter(({ subject }) => isVisible(subject)),
    })),
  );
  const isEmpty = $derived(days.every(({ rows }) => rows.length === 0));

  /** What is private must not stay on the screen. */
  const isVisible = (subject: CalendarRow["subject"]) =>
    privateArea.open ||
    subject.kind === "Busy" ||
    !subject.value.key.is_private;

  const withTitle = (key: MessageKey, event: EventSummary) =>
    t(locale, key).replace("{title}", () => titleOf(locale, event));

  async function load() {
    const wanted = { view, date };
    try {
      const calendar = await showCalendar(view, date);
      // Another page was chosen meanwhile.
      if (wanted.view !== view || wanted.date !== date) return;
      shown = calendar;
      if (trash) trash = await showDeletedEvents();
      failed = false;
    } catch {
      failed = true;
    }
  }

  function open(wanted: { view?: CalendarView; date?: string | null }) {
    view = wanted.view ?? view;
    if (wanted.date !== undefined) date = wanted.date;
    clear();
  }

  /** Whatever was said or asked before is over. */
  function clear() {
    problem = null;
    deleted = null;
    deleting = null;
  }

  async function openTrash() {
    clear();
    try {
      trash = await showDeletedEvents();
    } catch {
      failed = true;
    }
  }

  function closeTrash() {
    trash = null;
    problem = null;
  }

  async function change(
    changing: Promise<ChangeEventOutcome | EditEventOutcome>,
  ) {
    clear();
    try {
      const answer = await changing;
      const outcome = typeof answer === "string" ? answer : answer.kind;
      if (outcome !== "Saved") problem = "eventMissing";
      await load();
      return outcome === "Saved";
    } catch {
      problem = "taskNotSaved";
      return false;
    }
  }

  /** A series first asks which of its days. */
  function askToRemove(event: EventSummary, date: string) {
    if (!hasSingleDays(event)) {
      void remove(event, "All");
      return;
    }
    clear();
    scope = "OnlyThis";
    deleting = { event, date };
  }

  async function remove(event: EventSummary, scope: EventScope) {
    if (scope === "FromHereOn") {
      let removal: SeriesRemoval | undefined;
      const removing = deleteEventRest(dayKeyOf(event));
      const noting = removing.then((outcome: DeleteRestOutcome) => {
        if (outcome.kind !== "Deleted") return "Missing" as const;
        removal = outcome.value;
        return "Saved" as const;
      });
      if (await change(noting)) deleted = { event, scope, removal };
      return;
    }
    const removing =
      scope === "OnlyThis"
        ? deleteEventDay(dayKeyOf(event))
        : deleteEvent(event.key);
    if (await change(removing)) deleted = { event, scope };
  }

  function restore({ event, scope, removal }: NonNullable<typeof deleted>) {
    if (removal) return restoreEventRest(removal);
    return scope === "OnlyThis"
      ? restoreEventDay(dayKeyOf(event))
      : restoreEvent(event.key);
  }

  const bringBack = (last: NonNullable<typeof deleted>) =>
    change(restore($state.snapshot(last)));

  function deletedText({ event, scope }: NonNullable<typeof deleted>) {
    if (scope === "All") {
      const isSeries = event.is_recurring;
      return withTitle(isSeries ? "seriesDeleted" : "taskDeleted", event);
    }
    const day = formatDay(locale, startOf(event.time), { dateStyle: "medium" });
    const text = scope === "OnlyThis" ? "eventDayDeleted" : "eventRestDeleted";
    return withTitle(text, event).replace("{day}", () => day);
  }

  function finish(isBlockMissing = false) {
    creating = null;
    editing = null;
    problem = isBlockMissing ? "eventBlockMissing" : null;
    void load();
  }

  function create(calendar: CalendarSummary) {
    clear();
    const hour = (new Date().getHours() + 1) % 24;
    creating = newEvent(dayToBegin(calendar), hour, calendar.time_zone);
  }

  /** The day the event is on, for the trash. */
  const dayOf = ({ draft: { time } }: EventSummary) =>
    formatDay(locale, startOf(time), { dateStyle: "medium" });

  /** Also after a sync has read the calendar again. */
  const isAskedAbout = ({ key, time }: EventSummary, date: string) =>
    deleting?.date === date &&
    deleting.event.key.event_id === key.event_id &&
    startOf(deleting.event.time) === startOf(time);

  const isPast = ({ date }: CalendarDay) => !!shown && date < shown.today;

  $effect(() => {
    if (privateArea.open) return;
    if (editing?.key.is_private) editing = null;
    if (deleting?.event.key.is_private) deleting = null;
  });

  // Undoing is offered for a while. After that the trash still has it.
  $effect(() => {
    if (!deleted) return;
    const timer = setTimeout(() => (deleted = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  const isTrashOpen = $derived(trash !== null);

  // The back button of Android closes the trash first.
  $effect(() => {
    if (!isTrashOpen) return;
    return standInTheWay({ hasChanges: () => false, close: closeTrash });
  });

  $effect(() => {
    // Read again whenever a sync brings another household state, or the
    // private area opens or closes.
    void household;
    void privateArea.open;
    void view;
    void date;
    void load();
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

{#snippet deleteButton(event: EventSummary, date: string)}
  <button
    class="icon"
    aria-label={withTitle("deleteTask", event)}
    onclick={() => askToRemove(event, date)}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5" />
    </svg>
  </button>
{/snippet}

{#snippet scopeQuestion(event: EventSummary)}
  <form
    class="question"
    onsubmit={(submitted) => {
      submitted.preventDefault();
      void remove(event, scope);
    }}
    {@attach (question) => question.scrollIntoView({ block: "nearest" })}
  >
    <ScopeChoice question="scopeOfDelete" {event} bind:value={scope} />
    <button>{t(locale, "deleteChosen")}</button>
    <button type="button" class="quiet" onclick={() => (deleting = null)}>
      {t(locale, "cancel")}
    </button>
  </form>
{/snippet}

<PageFrame title={t(locale, title)}>
  {#if failed}
    <p role="alert">{t(locale, "calendarNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if creating && shown}
    <EventForm
      persons={shown.persons}
      draft={creating}
      timeZone={shown.time_zone}
      onsaved={finish}
      onclose={finish}
    />
  {:else if editing && shown}
    <EventForm
      persons={shown.persons}
      event={editing}
      draft={editing.draft}
      timeZone={shown.time_zone}
      onsaved={finish}
      onclose={finish}
    />
  {:else if trash}
    <p>{t(locale, "eventTrashIntro")}</p>
    <button class="quiet" onclick={closeTrash}>
      {t(locale, "backToCalendar")}
    </button>
    {@render notice()}
    <ul>
      {#each trash.filter((event) => privateArea.open || !event.key.is_private) as event (event.key.event_id)}
        <li>
          <EventView {event} hours={[dayOf(event)]}>
            <button
              class="quiet"
              aria-label={withTitle("restoreTask", event)}
              onclick={() => change(restoreEvent(event.key))}
            >
              {t(locale, "bringBack")}
            </button>
          </EventView>
        </li>
      {:else}
        <li class="empty">{t(locale, "noTasks")}</li>
      {/each}
    </ul>
    {@render lockedHint()}
  {:else if shown}
    {@const calendar = shown}
    <div class="chips" role="group" aria-label={t(locale, "calendarView")}>
      {#each calendarViews as name (name)}
        <button
          class="quiet"
          aria-pressed={view === name}
          onclick={() => open({ view: name })}
        >
          {t(locale, name === "Week" ? "viewWeek" : "viewMonth")}
        </button>
      {/each}
      <button class="quiet" onclick={() => open({ date: null })}>
        {t(locale, "groupToday")}
      </button>
    </div>
    <div class="period">
      <button
        class="icon"
        aria-label={t(locale, "pageBefore")}
        onclick={() => open({ date: turnPage(calendar, -1) })}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M15 5l-7 7 7 7" />
        </svg>
      </button>
      <h2 aria-live="polite">{periodName(locale, calendar)}</h2>
      <button
        class="icon"
        aria-label={t(locale, "pageAfter")}
        onclick={() => open({ date: turnPage(calendar, 1) })}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M9 5l7 7-7 7" />
        </svg>
      </button>
    </div>
    <button onclick={() => create(calendar)}>{t(locale, "newEvent")}</button>
    {@render notice()}
    {#if calendar.view === "Month"}
      <MonthView
        calendar={{ ...calendar, days }}
        onopen={(date) => open({ view: "Week", date })}
      />
    {:else}
      {#each days as day (day.date)}
        {#if day.rows.length > 0 || day.date === calendar.today || day.date === date}
          {@const notices = noticesOf(locale, day.rows)}
          <section class:past={isPast(day)}>
            <h3 aria-current={day.date === calendar.today ? "date" : undefined}>
              {formatDay(locale, day.date, {
                weekday: "long",
                day: "numeric",
                month: "long",
              })}
              {#if day.date === calendar.today}
                <span>{t(locale, "groupToday")}</span>
              {/if}
            </h3>
            {#if notices.length > 0}
              <p class="notices">{notices.join(" · ")}</p>
            {/if}
            <ul>
              {#each day.rows.filter((row) => !row.is_notice) as row, index (index)}
                <li>
                  {#if row.subject.kind === "Event"}
                    {@const event = row.subject.value}
                    <EventView
                      {event}
                      hours={hoursOf(locale, row, event.time)}
                      onedit={event.can_edit
                        ? () => {
                            clear();
                            editing = event;
                          }
                        : undefined}
                    >
                      {#if event.feed_name === null}
                        {@render deleteButton(event, day.date)}
                      {/if}
                    </EventView>
                    {#if isAskedAbout(event, day.date)}
                      {@render scopeQuestion(event)}
                    {/if}
                  {:else}
                    <BusyView {row} busy={row.subject.value} />
                  {/if}
                </li>
              {:else}
                {#if notices.length === 0}
                  <li class="nothing">{t(locale, "noEvents")}</li>
                {/if}
              {/each}
            </ul>
          </section>
        {/if}
      {/each}
      {#if isEmpty}
        <p class="empty">{t(locale, "emptyWeek")}</p>
      {/if}
    {/if}
    {@render lockedHint()}
    <button class="quiet" onclick={openTrash}>{t(locale, "eventTrash")}</button>
  {/if}
  {#if deleted && (privateArea.open || !deleted.event.key.is_private)}
    {@const last = deleted}
    <div class="undo" role="status">
      <span>{deletedText(last)}</span>
      <button class="quiet" onclick={() => bringBack(last)}>
        {t(locale, "undo")}
      </button>
    </div>
  {/if}
</PageFrame>

<style>
  .question {
    padding-bottom: 1rem;
    scroll-margin-bottom: 7rem;
  }

  .period {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.75rem;
  }

  .period h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: min(1.1rem, 6vw);
    text-align: center;
  }

  .period .icon {
    width: 48px;
  }

  .icon {
    flex: none;
    width: var(--touch-size);
    margin: 0;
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

  h3 {
    margin: 1.5rem 0 0;
    font-size: 1rem;
  }

  h3 span {
    margin-inline-start: 0.4rem;
    padding: 0.1rem 0.5rem;
    color: var(--on-accent);
    font-size: 0.8rem;
    background: var(--accent);
    border-radius: 1rem;
  }

  .past h3 {
    font-weight: 400;
  }

  section ul {
    margin-top: 0.25rem;
  }

  section li {
    border-bottom: 1px solid var(--line);
  }

  .notices {
    margin: 0;
    font-size: 0.9em;
    opacity: 0.85;
    overflow-wrap: anywhere;
  }

  .nothing {
    padding: 0.4rem 0;
    opacity: 0.85;
  }
</style>
