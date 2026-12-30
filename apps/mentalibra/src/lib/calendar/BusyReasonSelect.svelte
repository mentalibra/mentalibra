<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { busyReasons, reasonText, type BusyReason } from "./calendar.ts";

  type Props = { value: BusyReason };

  let { value = $bindable() }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  const keyOf = (reason: BusyReason) => JSON.stringify(reason);
  // One of a newer app stays unless somebody chooses another one.
  const first = value;
  const isKnown = busyReasons.some((reason) => keyOf(reason) === keyOf(first));
  const reasons = isKnown ? busyReasons : [first, ...busyReasons];

  const nameOf = (reason: BusyReason) => {
    if (reason.kind === "BusyOnly") return t(locale, "busyNoReason");
    if (reason.kind === "Title") return t(locale, "busyTitle");
    const isOther = reason.kind === "Category" && reason.value === "Unknown";
    return isOther ? t(locale, "busyOther") : reasonText(locale, reason, "");
  };
</script>

<div>
  <label for={id}>{t(locale, "busyReason")}</label>
  <select
    {id}
    value={keyOf(value)}
    onchange={({ currentTarget }) =>
      (value = JSON.parse(currentTarget.value) as BusyReason)}
  >
    {#each reasons as reason (keyOf(reason))}
      <option value={keyOf(reason)}>{nameOf(reason)}</option>
    {/each}
  </select>
  {#if value.kind === "Title"}
    <p>{t(locale, "busyTitleHint")}</p>
  {/if}
</div>

<style>
  div {
    margin-top: 1rem;
  }

  label {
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

  p {
    margin-top: 0.75rem;
    font-size: 0.9em;
  }
</style>
