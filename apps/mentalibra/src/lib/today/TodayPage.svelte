<script lang="ts">
  import BackupNotice from "#lib/backup/BackupNotice.svelte";
  import BusyView from "#lib/calendar/BusyView.svelte";
  import { hoursOf, type CalendarRow } from "#lib/calendar/calendar.ts";
  import EventView from "#lib/calendar/EventView.svelte";
  import { greetingKey, pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import DisputedRemovalView from "#lib/household/DisputedRemovalView.svelte";
  import {
    describeDevice,
    showDisputedRemovals,
    type DisputedRemoval,
  } from "#lib/household/disputes.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import {
    adviseNewSheet,
    dismissRecoveryNotices,
    showRecoveryNotices,
    type RecoveryNotices,
  } from "#lib/household/recovery.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import {
    listSyncNotices,
    syncNoticeText,
    type SyncNotice,
  } from "#lib/household/sync.ts";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import OfferView from "#lib/responsibilities/OfferView.svelte";
  import RunPage from "#lib/routines/RunPage.svelte";
  import { goalText, type RunSummary } from "#lib/routines/runs.ts";
  import DoneButton from "#lib/tasks/DoneButton.svelte";
  import FollowUpView from "#lib/tasks/FollowUpView.svelte";
  import TaskRowView from "#lib/tasks/TaskRowView.svelte";
  import {
    assignTask,
    completeTask,
    findTakingOn,
    isQuestion,
    reopenTask,
    rowKey,
    type AssignTaskOutcome,
    type AssignmentChoice,
    type TaskRow,
  } from "#lib/tasks/tasks.ts";
  import AutostartOffer from "#lib/settings/AutostartOffer.svelte";
  import UpdateNotice from "#lib/updates/UpdateNotice.svelte";
  import {
    millisUntilTomorrow,
    nothingCompleted,
    showToday,
    visibleToday,
    type TaskSection,
    type TodaySummary,
  } from "./today.ts";

  type Props = { household: HouseholdSummary; onbackup: () => void };

  let { household, onbackup }: Props = $props();

  const locale = pickLocale(navigator.language);
  const sectionLabels: Record<TaskSection, MessageKey> = {
    due_today: "dueToday",
    still_open: "stillOpenToday",
    unassigned: "unassignedToday",
  };

  let today = $state<TodaySummary | null>(null);
  /** Of the day that is shown, so that it changes at midnight too. */
  const dateText = $derived(
    new Intl.DateTimeFormat(locale, {
      weekday: "long",
      day: "numeric",
      month: "long",
    }).format(today ? new Date(`${today.date}T00:00:00`) : new Date()),
  );
  /** The routine that is accompanied. */
  let opened = $state.raw<RunSummary | null>(null);
  let failed = $state(false);
  /** What was completed here since the page opened or the day began. */
  let completed = $state(nothingCompleted());
  let problem = $state<MessageKey | null>(null);
  let sheetAdvised = $state(false);
  let notices = $state<RecoveryNotices | null>(null);
  let syncNotices = $state<SyncNotice[]>([]);
  let disputed = $state<DisputedRemoval[]>([]);
  const unanswered = $derived(
    disputed.filter((removal) => removal.counts === null),
  );
  const hasNotices = $derived(
    notices !== null &&
      (notices.sheet_joins.length > 0 ||
        notices.dropped_devices.length > 0 ||
        notices.sheet_replaced),
  );

  const visible = $derived(
    today && visibleToday(today, completed, privateArea.open),
  );

  let loads = 0;

  async function load() {
    const number = ++loads;
    try {
      const summary = await showToday();
      if (number !== loads) return; // It was read again meanwhile.
      if (today && today.date !== summary.date) completed = nothingCompleted();
      today = summary;
      failed = false;
    } catch {
      if (number === loads) failed = true;
    }
  }

  async function change(changing: Promise<AssignTaskOutcome>) {
    problem = null;
    try {
      const outcome = await changing;
      if (outcome === "Missing") problem = "taskMissing";
      await load();
      return outcome !== "Missing";
    } catch {
      problem = "taskNotSaved";
      return false;
    }
  }

  const forget = (section: TaskSection, row: TaskRow) =>
    (completed[section] = completed[section].filter(
      (done) => rowKey(done.row) !== rowKey(row),
    ));

  async function complete(section: TaskSection, row: TaskRow, index: number) {
    // First, so that the row does not vanish in between.
    completed[section] = [...completed[section], { row, index }];
    if (!(await change(completeTask(row)))) forget(section, row);
  }

  async function reopen(section: TaskSection, row: TaskRow) {
    if (await change(reopenTask(row))) forget(section, row);
  }

  const takeOn = (row: TaskRow, choice: AssignmentChoice) =>
    void change(assignTask(row, choice));

  $effect(() => {
    // Read again whenever a sync brings another household state, or the
    // private area opens or closes.
    void household;
    void privateArea.open;
    void load();
  });

  // At midnight another day begins. A phone may sleep through it.
  $effect(() => {
    void today;
    const timer = setTimeout(load, millisUntilTomorrow(new Date()));
    return () => clearTimeout(timer);
  });

  const onvisibilitychange = () => {
    if (document.visibilityState === "visible") void load();
  };

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    adviseNewSheet()
      .then((advised) => (sheetAdvised = advised))
      .catch(() => (sheetAdvised = false));
    showRecoveryNotices()
      .then((news) => (notices = news))
      .catch(() => (notices = null));
    listSyncNotices()
      .then((result) => (syncNotices = result))
      .catch(() => (syncNotices = []));
    showDisputedRemovals()
      .then((result) => (disputed = result))
      .catch(() => (disputed = []));
  });

  const dismiss = (read: RecoveryNotices) =>
    dismissRecoveryNotices(read)
      .then(showRecoveryNotices)
      .then((news) => (notices = news))
      .catch(() => {});
</script>

<svelte:document {onvisibilitychange} />

{#snippet calendarRow(row: CalendarRow)}
  {#if row.subject.kind === "Event"}
    {@const event = row.subject.value}
    <EventView {event} hours={hoursOf(locale, row, event.time)} />
  {:else}
    <BusyView {row} busy={row.subject.value} />
  {/if}
{/snippet}

{#if opened}
  <RunPage
    {household}
    begin={opened}
    onclose={() => {
      opened = null;
      void load();
    }}
  />
{:else}
  <PageFrame title={t(locale, greetingKey(new Date()))} lead={dateText}>
    <UpdateNotice />
    <AutostartOffer />
    <BackupNotice {household} onopen={onbackup} />
    {#if unanswered.length > 0}
      <section>
        <h2>{t(locale, "disputeTitle")}</h2>
        <p>{t(locale, "disputeIntro")}</p>
        {#key unanswered.map((removal) => removal.entry_id).join()}
          <DisputedRemovalView
            removals={unanswered}
            ondecided={(decided) => (disputed = decided)}
          />
        {/key}
      </section>
    {/if}
    {#if hasNotices && notices}
      <section role="status">
        {#each notices.sheet_joins as joined (joined.device_id)}
          <p>
            {t(locale, "sheetJoinNotice")}
            {joined.device_name} ({joined.member_name})
          </p>
        {/each}
        {#each notices.dropped_devices as device (device.device_id)}
          <p>
            {describeDevice(locale, device)}
            {t(locale, "droppedNotice")}
          </p>
        {/each}
        {#if notices.sheet_replaced}
          <p>{t(locale, "sheetReplaced")}</p>
        {/if}
        <button class="quiet" onclick={() => notices && dismiss(notices)}>
          {t(locale, "noticesRead")}
        </button>
      </section>
    {/if}
    {#each syncNotices as notice, index (index)}
      <p role="status">{syncNoticeText(locale, notice)}</p>
    {/each}
    {#if sheetAdvised}
      <p role="status">{t(locale, "newSheetAdvised")}</p>
    {/if}
    {#if failed}
      <p role="alert">{t(locale, "todayNotShown")}</p>
      <button onclick={load}>{t(locale, "tryAgain")}</button>
    {/if}
    {#if problem}
      <p role="alert">{t(locale, problem)}</p>
    {/if}
    {#if visible}
      {#if visible.isEmpty}
        <p>{t(locale, "nothingToday")}</p>
      {/if}
      {#if today && today.routines.length > 0}
        <h2>{t(locale, "routinesToday")}</h2>
        <ul class="routines">
          {#each today.routines as run (run.key.routine_id + run.key.day)}
            <li>
              <button onclick={() => (opened = run)}>
                <strong>{run.title}</strong>
                <span>{goalText(locale, run)}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if today && today.offers.length + today.task_offers.length + today.follow_ups.length > 0}
        <h2>{t(locale, "forYou")}</h2>
        {#each today.offers as row (row.offer?.offer_id)}
          {#if row.offer}
            <OfferView {row} offer={row.offer} hasTitle onchanged={load} />
          {/if}
        {/each}
        <ul>
          {#each today.task_offers as row (rowKey(row))}
            <TaskRowView {row} onoffer={load} />
          {/each}
          {#each today.follow_ups as row (rowKey(row))}
            <FollowUpView {row} onchanged={load} />
          {/each}
        </ul>
      {/if}
      {#if visible.events.length > 0}
        <h2>{t(locale, "eventsToday")}</h2>
        <ul class="events">
          {#each visible.events as row, index (index)}
            <li>{@render calendarRow(row)}</li>
          {/each}
        </ul>
      {/if}
      {#each visible.sections as { section, rows } (section)}
        <h2>{t(locale, sectionLabels[section])}</h2>
        <ul>
          {#each rows as row, index (rowKey(row))}
            {@const isDone = completed[section].some(
              (done) => rowKey(done.row) === rowKey(row),
            )}
            {@const takingOn = findTakingOn(row, today?.persons ?? [])}
            <TaskRowView
              {row}
              crossedOut={isDone}
              onanswered={isDone ? undefined : load}
            >
              {#snippet before()}
                {#if !isQuestion(row)}
                  <DoneButton
                    title={row.title}
                    {isDone}
                    onclick={() =>
                      isDone
                        ? reopen(section, row)
                        : complete(section, row, index)}
                  />
                {/if}
              {/snippet}
              {#if isDone}
                <button class="quiet" onclick={() => reopen(section, row)}>
                  {t(locale, "undo")}
                </button>
              {:else if section === "unassigned" && takingOn}
                <button
                  class="quiet"
                  aria-label={t(locale, "takeOnTask").replace(
                    "{title}",
                    () => row.title,
                  )}
                  onclick={() => takeOn(row, takingOn)}
                >
                  {t(locale, "takeOn")}
                </button>
              {/if}
            </TaskRowView>
          {/each}
        </ul>
      {/each}
      {#if visible.tomorrow}
        <h2>{t(locale, "tomorrow")}</h2>
        {@render calendarRow(visible.tomorrow)}
      {/if}
    {/if}
    {#if !privateArea.open}
      <p class="locked">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <rect x="5" y="11" width="14" height="9" rx="2" />
          <path d="M8 11V8a4 4 0 0 1 8 0v3" />
        </svg>
        {t(locale, "privateTasksLocked")}
      </p>
    {/if}
  </PageFrame>
{/if}

<style>
  h2 {
    margin: 1.75rem 0 0;
    font-size: 1.1rem;
  }

  ul {
    margin: 0.25rem 0 0;
    padding: 0;
    list-style: none;
  }

  .events li {
    border-bottom: 1px solid var(--line);
  }

  ul.routines {
    padding: 0;
    background: transparent;
  }

  .routines button {
    width: 100%;
    max-width: none;
    margin: 0.5rem 0 0;
    padding: 0.9rem 1.1rem;
    color: inherit;
    text-align: start;
    overflow-wrap: anywhere;
    background: var(--soft);
    border-radius: var(--radius-card);
  }

  .routines span {
    display: block;
    font-weight: 400;
  }

  .locked {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-top: 1.75rem;
    font-size: 0.9em;
    opacity: 0.85;
  }

  svg {
    flex: none;
    width: 1.2rem;
    height: 1.2rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
