<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import { mostLikely } from "#lib/sizes/sizes.ts";
  import type { AfterFields, Ending } from "./nextSteps.ts";
  import NextStepsFields from "./NextStepsFields.svelte";
  import type { PersonName } from "./tasks.ts";

  type Props = {
    value: AfterFields;
    persons: PersonName[];
    /** What can end once the task is done. */
    endings: Ending[];
    /** How many times something can follow from here on. */
    levels: number;
  };

  let { value = $bindable(), persons, endings, levels }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  /** An answer can always end the rhythm of the question itself. */
  const answerEndings = $derived<Ending[]>(
    endings.length > 0 ? endings : ["EndSeries"],
  );

  function choose() {
    if (value.asks === "Size") value.personId ||= mostLikely(persons);
  }
</script>

<label for={id}>{t(locale, "asks")}</label>
<select {id} bind:value={value.asks} onchange={choose}>
  <option value="">{t(locale, "asksNothing")}</option>
  <option value="YesNo">{t(locale, "asksYesNo")}</option>
  <option value="Size">{t(locale, "asksSize")}</option>
</select>
{#if value.asks === "YesNo"}
  <fieldset>
    <legend>{t(locale, "afterYes")}</legend>
    <NextStepsFields
      bind:value={value.yes}
      {persons}
      endings={answerEndings}
      {levels}
    />
  </fieldset>
  <fieldset>
    <legend>{t(locale, "afterNo")}</legend>
    <NextStepsFields
      bind:value={value.no}
      {persons}
      endings={answerEndings}
      {levels}
    />
  </fieldset>
{:else if value.asks === "Size"}
  <label for={`${id}-person`}>{t(locale, "sizePerson")}</label>
  <select id={`${id}-person`} bind:value={value.personId}>
    {#each persons as person (person.person_id)}
      <option value={person.person_id}>{person.name}</option>
    {/each}
  </select>
  <label for={`${id}-size`}>{t(locale, "sizeKind")}</label>
  <select id={`${id}-size`} bind:value={value.size}>
    <option value="Shoes">{t(locale, "sizeShoes")}</option>
    <option value="Clothes">{t(locale, "sizeClothes")}</option>
    <option value="Other">{t(locale, "sizeOther")}</option>
  </select>
  {#if value.size === "Other"}
    <Field
      label={t(locale, "sizeLabel")}
      bind:value={value.label}
      autocomplete="off"
    />
  {/if}
  <fieldset>
    <legend>{t(locale, "afterNewSize")}</legend>
    <p>{t(locale, "afterNewSizeHint")}</p>
    <NextStepsFields
      bind:value={value.newSize}
      {persons}
      endings={answerEndings}
      {levels}
    />
  </fieldset>
{:else}
  <NextStepsFields bind:value={value.done} {persons} {endings} {levels} />
{/if}

<style>
  label {
    display: block;
    margin: 1rem 0 0.4rem;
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

  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 600;
  }

  p {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }
</style>
