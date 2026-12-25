<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/lists/lists.css";
  import {
    calendarViews,
    dayToBegin,
    deleteEvent,
    formatDay,
    hoursText,
    hoursThere,
    newEvent,
    periodName,
    restoreEvent,
    showCalendar,
    showDeletedEvents,
    turnPage,
    type CalendarDay,
    type CalendarRow,
    type CalendarSummary,
    type CalendarView,
    type ChangeEventOutcome,
    type EventInput,
    type EventSummary,
  } from "./calendar.ts";
  import EventForm from "./EventForm.svelte";
  import EventView from "./EventView.svelte";
  import MonthView from "./MonthView.svelte";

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
  let deleted = $state<EventSummary | null>(null);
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

  const withTitle = (key: MessageKey, { draft }: EventSummary) =>
    t(locale, key).replace("{title}", () => draft.title);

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
    problem = null;
    deleted = null;
  }

  async function openTrash() {
    problem = null;
    deleted = null;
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

  async function change(changing: Promise<ChangeEventOutcome>) {
    deleted = null;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome === "Missing") problem = "eventMissing";
      await load();
      return outcome === "Saved";
    } catch {
      problem = "taskNotSaved";
      return false;
    }
  }

  async function remove(event: EventSummary) {
    if (await change(deleteEvent(event.key))) deleted = event;
  }

  function finish(isBlockMissing = false) {
    creating = null;
    editing = null;
    problem = isBlockMissing ? "eventBlockMissing" : null;
    void load();
  }

  function create(calendar: CalendarSummary) {
    deleted = null;
    problem = null;
    const hour = (new Date().getHours() + 1) % 24;
    creating = newEvent(dayToBegin(calendar), hour, calendar.time_zone);
  }

  /** When it is on this day, here and where it takes place. */
  function hoursOf(row: CalendarRow, event: EventSummary): string[] {
    const here = hoursText(locale, row) || t(locale, "wholeDay");
    const there = hoursThere(locale, row, event.time);
    return there ? [here, there] : [here];
  }

  /** The day the event is on, for the trash. */
  function dayOf({ draft: { time } }: EventSummary): string {
    const day = time.kind === "Timed" ? time.start : time.first_day;
    return formatDay(locale, day, { dateStyle: "medium" });
  }

  const isPast = ({ date }: CalendarDay) => !!shown && date < shown.today;

  $effect(() => {
    if (!privateArea.open && editing?.key.is_private) editing = null;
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

{#snippet deleteButton(event: EventSummary)}
  <button
    class="icon"
    aria-label={withTitle("deleteTask", event)}
    onclick={() => remove(event)}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5" />
    </svg>
  </button>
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
      event={editing.key}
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
            <ul>
              {#each day.rows as row, index (index)}
                <li>
                  {#if row.subject.kind === "Event"}
                    {@const event = row.subject.value}
                    <EventView
                      {event}
                      hours={hoursOf(row, event)}
                      onedit={event.can_edit
                        ? () => {
                            deleted = null;
                            problem = null;
                            editing = event;
                          }
                        : undefined}
                    >
                      {@render deleteButton(event)}
                    </EventView>
                  {:else}
                    {@const { name, is_me } = row.subject.value}
                    <p class="busy">
                      <strong>
                        {is_me
                          ? t(locale, "busyMe")
                          : t(locale, "busyPerson").replace(
                              "{name}",
                              () => name ?? t(locale, "somebody"),
                            )}
                      </strong>
                      <span>
                        {hoursText(locale, row) || t(locale, "wholeDay")}
                      </span>
                    </p>
                  {/if}
                </li>
              {:else}
                <li class="nothing">{t(locale, "noEvents")}</li>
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
  {#if deleted && (privateArea.open || !deleted.key.is_private)}
    {@const event = deleted}
    <div class="undo" role="status">
      <span>
        {withTitle(event.is_recurring ? "seriesDeleted" : "taskDeleted", event)}
      </span>
      <button class="quiet" onclick={() => change(restoreEvent(event.key))}>
        {t(locale, "undo")}
      </button>
    </div>
  {/if}
</PageFrame>

<style>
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

  .busy {
    margin: 0;
    padding: 0.4rem 0;
    overflow-wrap: anywhere;
  }

  .busy strong {
    font-weight: 600;
  }

  .busy span {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }

  .nothing {
    padding: 0.4rem 0;
    opacity: 0.85;
  }
</style>
