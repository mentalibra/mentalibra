<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { MAX_NOTE_CHARS } from "#lib/offers/offers.ts";
  import {
    handOver,
    listParts,
    partsText,
    type HandOverChoice,
    type PartOwnerName,
    type ResponsibilityRow,
  } from "./responsibilities.ts";

  type Props = {
    row: ResponsibilityRow;
    /** Never empty. */
    choices: HandOverChoice[];
    onchanged: () => void;
    onclose: () => void;
  };

  let { row, choices, onchanged, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const offered = $state.snapshot(choices);
  const partsOffered = listParts(offered);
  let parts = $state(partsOffered[0]!.join());
  const matching = $derived(
    offered.filter((choice) => choice.parts.join() === parts),
  );
  /** Whoever was chosen, if they can have these parts too. */
  let wanted = $state(JSON.stringify(offered[0]!.to));
  const chosen = $derived(
    matching.find(({ to }) => JSON.stringify(to) === wanted) ?? matching[0]!,
  );
  let note = $state("");
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  const nameOf = (owner: PartOwnerName) =>
    owner.kind === "Other"
      ? owner.value
      : owner.kind === "Me"
        ? t(locale, "toMe")
        : owner.kind === "Mentalibra"
          ? "Mentalibra"
          : t(locale, "leaveOpen");

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await handOver(
        row.responsibility_id,
        chosen,
        chosen.asked_name ? note : "",
      );
      if (outcome === "HandedOver" || outcome === "Offered") {
        onclose();
      } else problem = "responsibilityChanged";
      onchanged();
    } catch {
      problem = "responsibilityNotSaved";
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={submit}>
  {#if partsOffered.length > 1}
    <fieldset>
      <legend>{t(locale, "handOverWhat")}</legend>
      {#each partsOffered as part (part.join())}
        <label>
          <input type="radio" value={part.join()} bind:group={parts} />
          <span>{partsText(locale, part)}</span>
        </label>
      {/each}
    </fieldset>
  {:else}
    <p>{partsText(locale, partsOffered[0]!)}</p>
  {/if}
  <fieldset>
    <legend>{t(locale, "handOverTo")}</legend>
    {#each matching as choice (JSON.stringify(choice.to))}
      <label>
        <input
          type="radio"
          name="to"
          checked={choice === chosen}
          onchange={() => (wanted = JSON.stringify(choice.to))}
        />
        <span>{nameOf(choice.to_name)}</span>
      </label>
    {/each}
  </fieldset>
  {#if chosen.asked_name}
    {@const name = chosen.asked_name}
    <Field
      label={t(locale, "offerNote")}
      bind:value={note}
      maxlength={MAX_NOTE_CHARS}
      autocomplete="off"
    />
    <p class="hint">
      {t(locale, "handOverAsksFirst").replace("{name}", () => name)}
    </p>
  {/if}
  {#if row.offer?.kind === "WaitingForOther"}
    <p class="hint">{t(locale, "handOverReplaces")}</p>
  {/if}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  <button disabled={busy}>
    {#if chosen.asked_name}
      {@const name = chosen.asked_name}
      {t(locale, "handOverAsk").replace("{name}", () => name)}
    {:else}
      {t(locale, "save")}
    {/if}
  </button>
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>

<style>
  form {
    margin: 0.75rem 0 1.5rem;
    padding-left: 0.75rem;
    border-left: 3px solid var(--line);
  }

  fieldset {
    margin: 0.75rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    font-weight: 600;
    padding: 0;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
  }

  input[type="radio"] {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  .hint {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }
</style>
