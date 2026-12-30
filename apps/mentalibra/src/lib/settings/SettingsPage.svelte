<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { fieldTime, typedTime } from "#lib/tasks/tasks.ts";
  import UpdateSettings from "#lib/updates/UpdateSettings.svelte";
  import AutostartSettings from "./AutostartSettings.svelte";
  import {
    allowNotifications,
    leadChoices,
    leadText,
    saveReminderSettings,
    scheduleTestReminder,
    showReminderSettings,
    type NotificationAccess,
    type ReminderProblem,
    type ReminderSettings,
    type ReminderSettingsEdit,
  } from "./settings.ts";

  const locale = pickLocale(navigator.language);
  const problems: Record<ReminderProblem, MessageKey> = {
    MorningSummaryInQuietHours: "summaryInQuietHours",
    LeadTimeOutOfRange: "leadOutOfRange",
  };
  /** Where the morning summary begins if there was none. */
  const USUAL_SUMMARY = "07:00:00";

  /** As it is saved. */
  let saved = $state.raw<ReminderSettings | null>(null);
  let access = $state<NotificationAccess>("Allowed");
  let failed = $state(false);

  let isPushOn = $state(true);
  let lead = $state(0);
  let hasSummary = $state(true);
  let summaryAt = $state("");
  let quietFrom = $state("");
  let quietUntil = $state("");
  let isActive = $state(true);

  let problem = $state<ReminderProblem | null>(null);
  let failure = $state<"timeMissing" | "settingsNotSaved" | null>(null);
  let isSaved = $state(false);
  let test = $state<MessageKey | null>(null);
  let busy = $state(false);

  const edit = $derived.by<ReminderSettingsEdit | null>(() => {
    if (!saved) return null;
    const before = saved.preferences;
    return {
      preferences: {
        is_push_on: isPushOn,
        morning_summary_at: hasSummary
          ? typedTime(summaryAt, before.morning_summary_at)
          : null,
        quiet_from: typedTime(quietFrom, before.quiet_from) ?? "",
        quiet_until: typedTime(quietUntil, before.quiet_until) ?? "",
        event_lead_minutes: lead,
      },
      is_silent: !isActive,
    };
  });
  const isTimeMissing = $derived(
    !quietFrom || !quietUntil || (hasSummary && !summaryAt),
  );
  const hasChanges = $derived.by(() => {
    if (!saved || !edit) return false;
    const { preferences, is_silent } = saved;
    return JSON.stringify(edit) !== JSON.stringify({ preferences, is_silent });
  });

  async function load() {
    try {
      const shown = await showReminderSettings();
      const { preferences } = shown;
      saved = shown;
      access = shown.access;
      isPushOn = preferences.is_push_on;
      lead = preferences.event_lead_minutes;
      hasSummary = preferences.morning_summary_at !== null;
      summaryAt = fieldTime(preferences.morning_summary_at ?? USUAL_SUMMARY);
      quietFrom = fieldTime(preferences.quiet_from);
      quietUntil = fieldTime(preferences.quiet_until);
      isActive = !shown.is_silent;
      problem = null;
      failure = null;
      failed = false;
    } catch {
      failed = true;
    }
  }

  $effect(() => void load());

  /** Whoever comes back from the settings of the phone changed it there. */
  function onvisibilitychange() {
    if (document.visibilityState !== "visible") return;
    showReminderSettings()
      .then((shown) => (access = shown.access))
      .catch(() => {});
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !edit) return;
    problem = null;
    failure = null;
    leaving.asked = false;
    if (isTimeMissing) {
      failure = "timeMissing";
      return;
    }
    busy = true;
    const wasOn = saved?.preferences.is_push_on && !saved.is_silent;
    try {
      const outcome = await saveReminderSettings($state.snapshot(edit));
      if (outcome.kind === "Invalid") {
        problem = outcome.value;
        return;
      }
      await load();
      isSaved = true;
      const isNew = isPushOn && isActive && !wasOn;
      if (isNew && access === "NotAllowed") access = await allowNotifications();
    } catch {
      failure = "settingsNotSaved";
    } finally {
      busy = false;
    }
  }

  function useQuietEnd() {
    summaryAt = quietUntil;
    problem = null;
  }

  const allow = () =>
    allowNotifications()
      .then((answer) => (access = answer))
      .catch(() => {});

  async function sendTest() {
    try {
      const outcome = await scheduleTestReminder();
      if (outcome === "NotAllowed") access = "NotAllowed";
      test = outcome === "Scheduled" ? "testReminderScheduled" : null;
    } catch {
      test = "testReminderFailed";
    }
  }
</script>

<svelte:document {onvisibilitychange} />

{#snippet choice(label: MessageKey, hint: MessageKey | null)}
  <span>
    {t(locale, label)}
    {#if hint}<small>{t(locale, hint)}</small>{/if}
  </span>
{/snippet}

<PageFrame title={t(locale, "settingsTitle")}>
  {#if failed}
    <p role="alert">{t(locale, "settingsNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if saved}
    <h2>{t(locale, "reminders")}</h2>
    {#if access === "NotAllowed"}
      <p role="alert">{t(locale, "remindersNotAllowed")}</p>
      <button onclick={allow}>{t(locale, "allowNotifications")}</button>
    {:else if access === "Inexact"}
      <p role="status">{t(locale, "remindersInexact")}</p>
    {/if}
    <form
      novalidate
      onsubmit={save}
      oninput={() => {
        leaving.asked = false;
        isSaved = false;
        problem = null;
        failure = null;
      }}
    >
      <label class="choice">
        <input type="checkbox" bind:checked={isPushOn} />
        {@render choice("remindAtTime", "remindAtTimeHint")}
      </label>
      {#if isPushOn}
        <label class="select">
          {t(locale, "eventLead")}
          <select bind:value={lead}>
            {#each leadChoices(saved.preferences.event_lead_minutes) as minutes (minutes)}
              <option value={minutes}>{leadText(locale, minutes)}</option>
            {/each}
          </select>
        </label>
      {/if}
      <label class="choice">
        <input type="checkbox" bind:checked={hasSummary} />
        {@render choice("morningSummary", "morningSummaryHint")}
      </label>
      {#if hasSummary}
        <Field
          label={t(locale, "summaryTime")}
          bind:value={summaryAt}
          type="time"
          problem={problem === "MorningSummaryInQuietHours"
            ? t(locale, problems[problem])
            : undefined}
        />
        {#if problem === "MorningSummaryInQuietHours"}
          <button type="button" class="quiet" onclick={useQuietEnd}>
            {t(locale, "useTime").replace("{time}", () => quietUntil)}
          </button>
        {/if}
      {/if}
      <fieldset>
        <legend>{t(locale, "quietHours")}</legend>
        <p class="hint">{t(locale, "quietHoursHint")}</p>
        <div class="times">
          <Field
            label={t(locale, "quietFrom")}
            bind:value={quietFrom}
            type="time"
          />
          <Field
            label={t(locale, "quietUntil")}
            bind:value={quietUntil}
            type="time"
          />
        </div>
      </fieldset>
      <h2>{t(locale, "thisDevice")}</h2>
      <label class="choice">
        <input type="checkbox" bind:checked={isActive} />
        {@render choice("remindHere", "remindHereHint")}
      </label>
      {#if problem === "LeadTimeOutOfRange"}
        <p role="alert">{t(locale, problems[problem])}</p>
      {/if}
      {#if failure}
        <p role="alert">{t(locale, failure)}</p>
      {/if}
      {#if isSaved}
        <p role="status">{t(locale, "settingsSaved")}</p>
      {/if}
      {#if hasChanges}
        <DiscardQuestion hasChanges={() => hasChanges} onclose={load} />
      {/if}
      <button disabled={busy || !hasChanges}>{t(locale, "save")}</button>
    </form>

    <h2>{t(locale, "testReminder")}</h2>
    <p>{t(locale, "testReminderHint")}</p>
    <button class="quiet" onclick={sendTest}>
      {t(locale, "sendTestReminder")}
    </button>
    {#if test}
      <p role="status">{t(locale, test)}</p>
    {/if}
    <p class="hint">{t(locale, "remindersPrivacy")}</p>
  {/if}
  <AutostartSettings />
  <UpdateSettings />
</PageFrame>

<style>
  h2 {
    font-size: 1.1rem;
    margin: 2rem 0 0;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
    margin-top: 1rem;
  }

  .choice input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.8;
  }

  .select {
    display: block;
    margin-top: 1rem;
    font-weight: 600;
  }

  select {
    display: block;
    width: 100%;
    min-height: var(--touch-size);
    margin-top: 0.4rem;
    padding: 0.6rem;
    font: inherit;
    font-weight: 400;
    color: inherit;
    background: var(--ground);
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
  }

  fieldset {
    margin: 1.75rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 600;
  }

  .times {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1rem;
  }

  .times > :global(*) {
    flex: 1 1 7rem;
    margin-top: 0.75rem;
  }

  .hint {
    font-size: 0.9em;
  }
</style>
