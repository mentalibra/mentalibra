<script lang="ts">
  import { tick } from "svelte";
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/lists/lists.css";
  import { weekdayNames } from "#lib/tasks/rhythm.ts";
  import WeekPlanSheet from "./WeekPlanSheet.svelte";
  import {
    chooseSymbol,
    dayParts,
    detailsText,
    partNames,
    pictureOf,
    printPage,
    showWeekPlan,
    symbolNames,
    type PlanLook,
    type WeekPlanChoice,
    type WeekPlanRow,
    type WeekPlanSummary,
  } from "./weekplan.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  const looks: [PlanLook, MessageKey][] = [
    ["Adults", "planForAdults"],
    ["Children", "planForChildren"],
  ];
  let look = $state<PlanLook>("Adults");
  let personIds = $state<string[]>([]);
  let withUnassigned = $state(false);
  let isOneWeek = $state(false);
  /** Empty while somebody types a date. */
  let weekOf = $state("");
  let times = $state(true);
  let shown = $state.raw<WeekPlanSummary | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);
  /** What somebody chooses a picture for. */
  let opened = $state.raw<WeekPlanRow | null>(null);

  const week = $derived(isOneWeek && weekOf ? weekOf : null);
  const choice = $derived<WeekPlanChoice>({
    person_ids: personIds,
    with_unassigned: personIds.length === 0 || withUnassigned,
    week_of: week,
  });
  /** With one person, it would be the same name everywhere. */
  const names = $derived(personIds.length !== 1);
  const sheetTitle = $derived.by(() => {
    const chosen = (shown?.persons ?? [])
      .filter(({ person_id: id }) => personIds.includes(id))
      .map(({ name }) => name);
    if (chosen.length === 0) return t(locale, "weekPlanTitle");
    const list = new Intl.ListFormat(locale).format(chosen);
    return t(locale, "planFor").replace("{names}", () => list);
  });
  const isEmpty = $derived(
    shown?.days.every((day) => dayParts.every((part) => !day[part].length)),
  );

  /** Whether it is still the same plan. */
  async function load(wanted: WeekPlanChoice): Promise<boolean> {
    try {
      const summary = await showWeekPlan(wanted);
      if (wanted !== choice) return false; // Chosen differently meanwhile.
      const isSame = JSON.stringify(shown) === JSON.stringify(summary);
      if (!isSame) shown = summary;
      if (problem === "planNotShown") problem = null;
      return isSame;
    } catch {
      // Nobody should print what may have become private.
      shown = null;
      problem = "planNotShown";
      return false;
    }
  }

  async function print() {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      if (await load(choice)) {
        await tick();
        await printPage(sheetTitle);
      } else {
        problem ??= "planChanged";
      }
    } catch {
      problem = "planNotPrinted";
    } finally {
      busy = false;
    }
  }

  async function choose({ target }: WeekPlanRow, symbol: string | null) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await chooseSymbol(target, symbol);
      if (outcome === "Missing") problem = "symbolMissing";
      opened = null;
      await load(choice);
    } catch {
      problem = "symbolNotSaved";
    } finally {
      busy = false;
    }
  }

  function open(row: WeekPlanRow) {
    problem = null;
    opened = row;
  }

  function chooseWeek() {
    if (isOneWeek && !weekOf) weekOf = shown?.today ?? "";
  }

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load(choice);
  });

  // The back button of Android closes the pictures first.
  $effect(() => {
    if (!opened) return;
    return standInTheWay({
      hasChanges: () => false,
      close: () => (opened = null),
    });
  });
</script>

{#snippet pictureButton(
  row: WeekPlanRow,
  symbol: string | null,
  label: MessageKey,
)}
  <button
    class="quiet"
    aria-pressed={row.symbol === symbol}
    disabled={busy}
    onclick={() => choose(row, symbol)}
  >
    {#if symbol}<img src={pictureOf(symbol)} alt="" />{/if}
    <span>{t(locale, label)}</span>
  </button>
{/snippet}

<div class="screen">
  {#if opened}
    {@const row = opened}
    <PageFrame
      title={t(locale, "symbolChoose").replace("{title}", () => row.title)}
    >
      {#if problem}<p role="alert">{t(locale, problem)}</p>{/if}
      <div class="pictures">
        {@render pictureButton(row, null, "symbolNone")}
        {#each Object.entries(symbolNames) as [symbol, label] (symbol)}
          {@render pictureButton(row, symbol, label)}
        {/each}
      </div>
      <button class="quiet" onclick={() => (opened = null)}>
        {t(locale, "cancel")}
      </button>
    </PageFrame>
  {:else}
    <PageFrame title={t(locale, "weekPlanTitle")}>
      <p>{t(locale, "weekPlanIntro")}</p>
      <div class="chips" role="group" aria-label={t(locale, "planLook")}>
        {#each looks as [name, label] (name)}
          <button
            class="quiet"
            aria-pressed={look === name}
            onclick={() => (look = name)}
          >
            {t(locale, label)}
          </button>
        {/each}
      </div>
      {#if shown}
        {@const plan = shown}
        <fieldset>
          <legend>{t(locale, "planPersons")}</legend>
          {#each plan.persons as person (person.person_id)}
            <label>
              <input
                type="checkbox"
                value={person.person_id}
                bind:group={personIds}
              />
              <span>{person.name}</span>
            </label>
          {/each}
          {#if personIds.length > 0}
            <label>
              <input type="checkbox" bind:checked={withUnassigned} />
              <span>{t(locale, "planUnassigned")}</span>
            </label>
          {:else}
            <p class="note">{t(locale, "planPersonsHint")}</p>
          {/if}
        </fieldset>
        <label>
          <input
            type="checkbox"
            bind:checked={isOneWeek}
            onchange={chooseWeek}
          />
          <span>
            {t(locale, "planOneWeek")}
            <small>{t(locale, "planOneWeekHint")}</small>
          </span>
        </label>
        {#if isOneWeek}
          <Field
            label={t(locale, "planWeekOf")}
            type="date"
            bind:value={weekOf}
          />
        {/if}
        <label>
          <input type="checkbox" bind:checked={times} />
          <span>{t(locale, "planTimes")}</span>
        </label>
        <button disabled={busy || isEmpty} onclick={print}>
          {t(locale, "planPrint")}
        </button>
        <p class="note">{t(locale, "planPrintHint")}</p>
        {#if problem}<p role="alert">{t(locale, problem)}</p>{/if}
        {#if isEmpty}
          <p class="empty">{t(locale, "planEmpty")}</p>
        {:else}
          <h2>{t(locale, "planPreview")}</h2>
          <!-- The list below says the same. -->
          <div class="preview" aria-hidden="true">
            <WeekPlanSheet
              title={sheetTitle}
              days={plan.days}
              {look}
              {times}
              {names}
              {week}
            />
          </div>
          <p class="note">{t(locale, "planPicturesHint")}</p>
          {#each weekdayNames(locale, "long") as { day, name }, index (day)}
            {@const parts = plan.days[index]}
            <h2>{name}</h2>
            {#each dayParts.filter((part) => parts[part].length) as part (part)}
              <h3>{t(locale, partNames[part])}</h3>
              <ul>
                {#each parts[part] as row, place (place)}
                  {@const picture = pictureOf(row.symbol)}
                  <li>
                    <button class="open" onclick={() => open(row)}>
                      <span class="picture">
                        {#if picture}<img src={picture} alt="" />{/if}
                      </span>
                      <span>
                        <strong>{row.title}</strong>
                        <small>
                          {detailsText(locale, row, { times, names })}
                        </small>
                      </span>
                    </button>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="note">{t(locale, "planNothing")}</p>
            {/each}
          {/each}
          <p class="hint">{t(locale, "planPicturesFrom")}</p>
        {/if}
      {:else if problem}
        <p role="alert">{t(locale, problem)}</p>
        <button onclick={() => load(choice)}>{t(locale, "tryAgain")}</button>
      {/if}
    </PageFrame>
  {/if}
</div>
{#if shown}
  <div class="paper">
    <WeekPlanSheet
      title={sheetTitle}
      days={shown.days}
      {look}
      {times}
      {names}
      {week}
    />
  </div>
{/if}

<style>
  .paper {
    display: none;
  }

  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 600;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
    overflow-wrap: anywhere;
  }

  input[type="checkbox"] {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  small {
    display: block;
    font-weight: 400;
  }

  small,
  .note {
    font-size: 0.9em;
    opacity: 0.85;
  }

  fieldset + label {
    margin-top: 0.75rem;
  }

  h3 {
    margin: 0.75rem 0 0;
    font-size: 0.9em;
    font-weight: 600;
    opacity: 0.85;
  }

  .preview {
    margin-top: 0.75rem;
    padding: 2.5%;
    background: #fff;
    border: 1px solid var(--line);
  }

  .screen li {
    border-bottom: 1px solid var(--line);
  }

  .screen .open {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    max-width: 100%;
    margin: 0;
    padding: 0.35rem 0;
    color: inherit;
    text-align: start;
    background: transparent;
  }

  .picture {
    flex: none;
    width: 2.75rem;
    height: 2.75rem;
  }

  /* The pictures have black outlines. */
  .picture:has(img),
  .pictures img {
    background: #fff;
    border-radius: var(--radius);
  }

  .picture img {
    display: block;
    width: 100%;
  }

  .pictures {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(6.5rem, 1fr));
    gap: 0.5rem;
    margin-top: 1rem;
  }

  .screen .pictures button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    max-width: none;
    margin: 0;
    padding: 0.5rem 0.25rem;
    border-color: var(--line);
    font-weight: 400;
    font-size: 0.9rem;
  }

  .screen .pictures button[aria-pressed="true"] {
    border: 3px solid var(--accent);
    font-weight: 600;
  }

  .pictures img {
    width: 3.5rem;
    height: 3.5rem;
  }

  @media print {
    .screen {
      display: none;
    }

    .paper {
      display: block;
    }
  }
</style>
