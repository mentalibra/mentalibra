<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import type { PersonName } from "#lib/tasks/tasks.ts";
  import {
    mostLikely,
    saveSize,
    type SizeInput,
    type SizeKind,
    type SizeProblem,
  } from "./sizes.ts";

  type Props = {
    persons: PersonName[];
    today: string;
    onsaved: () => void;
    onclose: () => void;
  };

  let { persons, today, onsaved, onclose }: Props = $props();

  const kinds: SizeKind["kind"][] = ["Shoes", "Clothes", "Other"];
  const problems: Record<SizeProblem, MessageKey> = {
    PersonMissing: "sizePersonMissing",
    LabelMissing: "sizeLabelMissing",
    LabelTooLong: "sizeLabelTooLong",
    ValueMissing: "sizeValueMissing",
    ValueTooLong: "sizeValueTooLong",
    DateInFuture: "sizeDateInFuture",
  };
  const locale = pickLocale(navigator.language);
  const id = $props.id();
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  let personId = $state(mostLikely(persons));
  let kind = $state<SizeKind["kind"]>("Shoes");
  let label = $state("");
  let value = $state("");
  // svelte-ignore state_referenced_locally
  let measuredOn = $state(today);
  let problem = $state<SizeProblem | null>(null);
  let failed = $state(false);
  let busy = $state(false);

  const input = $derived<SizeInput>({
    person_id: personId,
    kind: kind === "Other" ? { kind, value: label } : { kind },
    value,
    // An empty field is no day at all.
    measured_on: measuredOn || today,
  });
  const written = () => JSON.stringify(input);
  const atFirst = written();
  const hasChanges = () => written() !== atFirst;
  const problemOf = (...of: SizeProblem[]) =>
    problem && of.includes(problem) ? t(locale, problems[problem]) : undefined;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = null;
    failed = false;
    leaving.asked = false;
    try {
      const outcome = await saveSize($state.snapshot(input));
      if (outcome.kind === "Invalid") problem = outcome.value;
      else onsaved();
    } catch {
      failed = true;
    } finally {
      busy = false;
    }
  }
</script>

<form
  novalidate
  onsubmit={submit}
  oninput={() => {
    leaving.asked = false;
    problem = null;
  }}
>
  <label for={`${id}-person`}>{t(locale, "sizePerson")}</label>
  <select id={`${id}-person`} bind:value={personId}>
    {#each persons as person (person.person_id)}
      <option value={person.person_id}>{person.name}</option>
    {/each}
  </select>
  {#if problemOf("PersonMissing")}
    <p role="alert">{problemOf("PersonMissing")}</p>
  {/if}
  <label for={`${id}-kind`}>{t(locale, "sizeKind")}</label>
  <select id={`${id}-kind`} bind:value={kind}>
    {#each kinds as name (name)}
      <option value={name}>{t(locale, `size${name}`)}</option>
    {/each}
  </select>
  {#if kind === "Other"}
    <Field
      label={t(locale, "sizeLabel")}
      problem={problemOf("LabelMissing", "LabelTooLong")}
      bind:value={label}
      autocomplete="off"
    />
  {/if}
  <Field
    label={t(locale, "sizeValue")}
    problem={problemOf("ValueMissing", "ValueTooLong")}
    bind:value
    autocomplete="off"
  />
  <Field
    label={t(locale, "sizeMeasuredOn")}
    problem={problemOf("DateInFuture")}
    bind:value={measuredOn}
    type="date"
    max={today}
  />
  {#if failed}
    <p role="alert">{t(locale, "sizeNotSaved")}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  <button disabled={busy}>{t(locale, "save")}</button>
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>

<style>
  label {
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
</style>
