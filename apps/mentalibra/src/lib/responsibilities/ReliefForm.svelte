<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { agreeOnRelief, type ReliefSummary } from "./responsibilities.ts";

  type Props = {
    responsibilityId: string;
    relief: ReliefSummary;
    onchanged: () => void;
  };

  let { responsibilityId, relief, onchanged }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function choose(select: HTMLSelectElement) {
    busy = true;
    problem = null;
    try {
      const outcome = await agreeOnRelief(
        responsibilityId,
        select.value || null,
      );
      if (outcome === "NotAllowed") problem = "reliefNotAllowed";
      if (outcome === "NotAvailable") problem = "privateNotAvailable";
    } catch {
      problem = "responsibilityNotSaved";
    } finally {
      busy = false;
      // Nothing is to look chosen that was not kept.
      if (problem) select.value = relief.member_id ?? "";
      onchanged();
    }
  }
</script>

<label for={id}>{t(locale, "reliefQuestion")}</label>
<select
  {id}
  value={relief.member_id ?? ""}
  disabled={busy}
  onchange={(event) => choose(event.currentTarget)}
>
  <option value="">{t(locale, "reliefNobody")}</option>
  {#each relief.choices as { member_id, name } (member_id)}
    <option value={member_id}>{name}</option>
  {/each}
</select>
<p>{t(locale, "reliefHint")}</p>
{#if problem}
  <p role="alert">{t(locale, problem)}</p>
{/if}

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

  p {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }
</style>
