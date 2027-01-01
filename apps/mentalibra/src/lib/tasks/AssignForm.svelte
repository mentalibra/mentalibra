<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import { MAX_NOTE_CHARS } from "#lib/offers/offers.ts";
  import type { AssignmentChoice, AssignmentScope, TaskRow } from "./tasks.ts";

  type Props = {
    /** With at least one choice. */
    row: TaskRow;
    onassign: (
      choice: AssignmentChoice,
      note: string,
      isUrgent: boolean,
    ) => void;
    onclose: () => void;
  };

  let { row, onassign, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const choices = $state.snapshot(row.choices);
  const scopes = [...new Set(choices.map((choice) => choice.scope))];
  let scope = $state<AssignmentScope>(scopes[0]!);
  const matching = $derived(choices.filter((one) => one.scope === scope));
  /** Whoever was chosen, if they can have it for this long too. */
  let wanted = $state(choices[0]!.assignee);
  const chosen = $derived(
    matching.find(({ assignee }) => assignee === wanted) ?? matching[0]!,
  );
  let note = $state("");
  let isUrgent = $state(false);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (chosen.asked_name) onassign(chosen, note, isUrgent);
    else onassign(chosen, "", false);
  }
</script>

<form onsubmit={submit}>
  {#if row.is_recurring && scopes.length > 1}
    <fieldset>
      <legend>{t(locale, "assignScope")}</legend>
      <label>
        <input type="radio" value="OnlyThisTime" bind:group={scope} />
        {t(locale, "onlyThisTime")}
      </label>
      <label>
        <input type="radio" value="FromNowOn" bind:group={scope} />
        {t(locale, "fromNowOn")}
      </label>
    </fieldset>
  {/if}
  <fieldset>
    <legend>{t(locale, "handOverTo")}</legend>
    {#each matching as choice (choice.assignee)}
      <label>
        <input
          type="radio"
          name="to"
          checked={choice === chosen}
          onchange={() => (wanted = choice.assignee)}
        />
        <span>
          {choice.assignee_name ??
            t(locale, choice.assignee === null ? "leaveOpen" : "toMe")}
        </span>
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
    <label class="urgent">
      <input type="checkbox" bind:checked={isUrgent} />
      <span>
        {t(locale, "offerUrgent")}
        <small>{t(locale, "offerUrgentHint")}</small>
      </span>
    </label>
    <p class="hint">
      {t(locale, "handOverAsksFirst").replace("{name}", () => name)}
    </p>
    {#if row.offer?.kind === "WaitingForOther"}
      <p class="hint">{t(locale, "handOverReplaces")}</p>
    {/if}
  {/if}
  <button>
    {#if chosen.asked_name}
      {@const name = chosen.asked_name}
      {t(locale, "handOverAsk").replace("{name}", () => name)}
    {:else}
      {t(locale, "save")}
    {/if}
  </button>
  <button type="button" class="quiet" onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>

<style>
  form {
    padding-bottom: 1rem;
  }

  fieldset {
    margin: 1rem 0 0;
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

  .urgent {
    margin-top: 0.75rem;
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.8;
  }

  .hint {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }

  input[type="radio"],
  input[type="checkbox"] {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }
</style>
