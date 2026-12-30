<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    rhythmUnits,
    weekdayNames,
    weekdayOf,
    type Rhythm,
    type RhythmUnit,
  } from "./rhythm.ts";

  type Props = {
    /** The day the task is due. */
    date: string;
    value: Rhythm | null;
  };

  let { date, value = $bindable() }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  const names: Record<RhythmUnit, MessageKey> = {
    Days: "repeatDays",
    Weeks: "repeatWeeks",
    Months: "repeatMonths",
    Years: "repeatYears",
  };

  function choose(unit: string) {
    const found = rhythmUnits.find((name) => name === unit);
    value = found
      ? {
          every: 1,
          unit: found,
          weekdays: found === "Weeks" ? [weekdayOf(date)] : [],
        }
      : null;
  }
</script>

<div>
  <label for={id}>{t(locale, "repeat")}</label>
  <select
    {id}
    value={value?.unit ?? ""}
    onchange={(event) => choose(event.currentTarget.value)}
  >
    <option value="">{t(locale, "repeatNever")}</option>
    {#each rhythmUnits as unit (unit)}
      <option value={unit}>{t(locale, names[unit])}</option>
    {/each}
  </select>
</div>
{#if value}
  <Field
    label={t(locale, `repeatEvery${value.unit}`)}
    type="number"
    inputmode="numeric"
    min="1"
    max="999"
    required
    bind:value={value.every}
  />
  {#if value.unit === "Weeks"}
    <fieldset>
      <legend>{t(locale, "repeatOn")}</legend>
      {#each weekdayNames(locale, "short") as { day, name } (day)}
        <label>
          <input type="checkbox" value={day} bind:group={value.weekdays} />
          <span>{name}</span>
        </label>
      {/each}
    </fieldset>
  {/if}
{/if}

<style>
  div {
    margin-top: 1.25rem;
  }

  div label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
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

  fieldset {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1.25rem;
    margin: 1rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    font-weight: 600;
    padding: 0;
  }

  fieldset label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--touch-size);
  }

  input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }
</style>
