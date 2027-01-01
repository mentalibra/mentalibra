<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { seasons, suggestSeasonDate, type Season } from "./season.ts";

  type Props = {
    /** Gets the next day so long before the season. */
    onsuggest: (date: string) => void;
  };

  let { onsuggest }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  let season = $state<Season | "">("");
  let monthsBefore = $state(2);
  let failed = $state(false);

  let requests = 0;

  async function suggest() {
    if (!season) return;
    const number = ++requests;
    failed = false;
    try {
      const date = await suggestSeasonDate(season, monthsBefore);
      if (number === requests) onsuggest(date);
    } catch {
      if (number === requests) failed = true;
    }
  }
</script>

<div>
  <label for={id}>{t(locale, "season")}</label>
  <select {id} bind:value={season} onchange={suggest}>
    <option value="" disabled>{t(locale, "seasonNone")}</option>
    {#each seasons as name (name)}
      <option value={name}>{t(locale, `season${name}`)}</option>
    {/each}
  </select>
  <label for={`${id}-months`}>{t(locale, "seasonMonths")}</label>
  <select id={`${id}-months`} bind:value={monthsBefore} onchange={suggest}>
    {#each { length: 12 }, months (months)}
      <option value={months}>{months}</option>
    {/each}
  </select>
  <p>{t(locale, "seasonHint")}</p>
  {#if failed}
    <p role="alert">{t(locale, "seasonFailed")}</p>
  {/if}
</div>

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

  p {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }
</style>
