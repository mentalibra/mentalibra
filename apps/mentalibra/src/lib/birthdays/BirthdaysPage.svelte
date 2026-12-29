<script lang="ts">
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    addBirthdays,
    showCandidates,
    toInput,
    toYearlyDate,
    wholeNumber,
    type BirthdayProblem,
    type BirthdayRow,
  } from "./birthdays.ts";

  type Props = { household: HouseholdSummary; oncalendar: () => void };

  let { household, oncalendar }: Props = $props();

  const problems: Record<BirthdayProblem, MessageKey> = {
    PersonMissing: "birthdayPersonMissing",
    NameMissing: "birthdayNameMissing",
    NameTooLong: "birthdayNameTooLong",
    NoSuchDate: "birthdayNoSuchDate",
    LeadOutOfRange: "birthdayLeadOutOfRange",
  };
  const locale = pickLocale(navigator.language);
  const id = $props.id();
  const months = Array.from({ length: 12 }, (_, month) =>
    new Intl.DateTimeFormat(locale, { month: "long" }).format(
      new Date(2024, month, 1),
    ),
  );
  let candidates = $state.raw<BirthdayRow[] | null>(null);
  let chosen = $state<string[]>([]);
  let name = $state("");
  let day = $state("");
  let month = $state(1);
  let year = $state("");
  let hasGift = $state(true);
  let giftDays = $state("14");
  let problem = $state<BirthdayProblem | null>(null);
  let message = $state<MessageKey | null>(null);
  let isSaved = $state(false);
  let failed = $state(false);
  let busy = $state(false);

  const isTyped = $derived([name, day, year].some((text) => `${text}`.trim()));

  async function load() {
    try {
      candidates = await showCandidates();
      failed = false;
    } catch {
      failed = true;
    }
  }

  function collect() {
    const days = hasGift ? wholeNumber(giftDays, 999) : null;
    const persons = (candidates ?? []).filter((it) =>
      chosen.includes(it.person_id),
    );
    const inputs = persons.map((person) =>
      toInput(locale, person, toYearlyDate(person.birth_date), days),
    );
    if (isTyped) {
      const typed = {
        day: wholeNumber(day, 31),
        month,
        year: `${year}`.trim() ? wholeNumber(year, 9999) : null,
      };
      inputs.push(toInput(locale, { person_id: null, name }, typed, days));
    }
    return inputs;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const inputs = collect();
    problem = null;
    message = null;
    isSaved = false;
    if (inputs.length === 0) {
      message = "birthdayNobodyChosen";
      return;
    }
    busy = true;
    try {
      const outcome = await addBirthdays(inputs);
      if (outcome.kind === "Invalid") problem = outcome.value;
      else {
        chosen = [];
        name = day = year = "";
        leaving.asked = false;
        isSaved = true;
        await load();
      }
    } catch {
      message = "birthdaysNotSaved";
    } finally {
      busy = false;
    }
  }

  function describe(row: BirthdayRow) {
    const date = new Date(`${row.birth_date}T00:00:00`);
    const text = new Intl.DateTimeFormat(locale, { dateStyle: "long" });
    return text.format(date);
  }

  const problemOf = (...of: BirthdayProblem[]) =>
    problem && of.includes(problem) ? t(locale, problems[problem]) : undefined;

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });
</script>

<PageFrame title={t(locale, "birthdaysTitle")}>
  {#if failed}
    <p role="alert">{t(locale, "birthdaysNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if candidates}
    <p>{t(locale, "birthdaysIntro")}</p>
    {#if isSaved}
      <p role="status">{t(locale, "birthdaysSaved")}</p>
      <button class="quiet" onclick={oncalendar}>
        {t(locale, "birthdaysOpenCalendar")}
      </button>
    {/if}
    <form
      novalidate
      onsubmit={submit}
      oninput={() => {
        problem = null;
        message = null;
        isSaved = false;
      }}
    >
      {#if candidates.length}
        <fieldset>
          <legend>{t(locale, "birthdaysKnown")}</legend>
          {#each candidates as row (row.person_id)}
            <label class="choice">
              <input
                type="checkbox"
                value={row.person_id}
                bind:group={chosen}
              />
              <span>
                {row.name}
                <small>
                  {row.is_added
                    ? `${describe(row)} · ${t(locale, "birthdayIsAdded")}`
                    : describe(row)}
                </small>
              </span>
            </label>
          {/each}
          {#if problemOf("PersonMissing")}
            <p role="alert">{problemOf("PersonMissing")}</p>
          {/if}
        </fieldset>
      {/if}
      <fieldset>
        <legend>{t(locale, "birthdaySomebodyElse")}</legend>
        <Field
          label={t(locale, "birthdayName")}
          problem={problemOf("NameMissing", "NameTooLong")}
          bind:value={name}
          autocomplete="off"
        />
        <div class="date">
          <Field
            label={t(locale, "birthdayDay")}
            bind:value={day}
            inputmode="numeric"
            autocomplete="off"
            maxlength={2}
          />
          <div>
            <label for={`${id}-month`}>{t(locale, "birthdayMonth")}</label>
            <select id={`${id}-month`} bind:value={month}>
              {#each months as text, index (text)}
                <option value={index + 1}>{text}</option>
              {/each}
            </select>
          </div>
        </div>
        <Field
          label={t(locale, "birthdayYear")}
          bind:value={year}
          inputmode="numeric"
          autocomplete="off"
          maxlength={4}
        />
        {#if problemOf("NoSuchDate")}
          <p role="alert">{problemOf("NoSuchDate")}</p>
        {/if}
      </fieldset>
      <fieldset>
        <legend>{t(locale, "birthdayGift")}</legend>
        <label class="choice">
          <input type="checkbox" bind:checked={hasGift} />
          <span>
            {t(locale, "birthdayHasGift")}
            <small>{t(locale, "birthdayHasGiftHint")}</small>
          </span>
        </label>
        {#if hasGift}
          <Field
            label={t(locale, "birthdayGiftDays")}
            problem={problemOf("LeadOutOfRange")}
            bind:value={giftDays}
            inputmode="numeric"
            autocomplete="off"
            maxlength={3}
          />
        {/if}
      </fieldset>
      {#if message}
        <p role="alert">{t(locale, message)}</p>
      {/if}
      <button disabled={busy}>{t(locale, "birthdaysAdd")}</button>
    </form>
  {/if}
</PageFrame>

<style>
  fieldset {
    margin: 1.75rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 600;
    font-size: 1.1em;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
    margin-top: 0.5rem;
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

  .date {
    display: grid;
    grid-template-columns: 5rem 1fr;
    gap: 1rem;
  }

  .date label {
    display: block;
    margin: 1.25rem 0 0.4rem;
    font-weight: 600;
  }

  select {
    width: 100%;
    min-height: var(--touch-size);
    font: inherit;
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
    color: inherit;
    background: var(--ground);
  }

  form > button {
    margin-top: 1.75rem;
  }
</style>
