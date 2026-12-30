<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import AssigneeSelect from "./AssigneeSelect.svelte";
  import {
    suggestAssignee,
    usualScope,
    type AssignmentScope,
    type PersonName,
    type TaskRow,
  } from "./tasks.ts";

  type Props = {
    row: TaskRow;
    persons: PersonName[];
    onassign: (assignee: string | null, scope: AssignmentScope) => void;
    onclose: () => void;
  };

  let { row, persons, onassign, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  let assignee = $state(suggestAssignee(row, persons));
  // svelte-ignore state_referenced_locally
  let scope = $state<AssignmentScope>(usualScope(row));

  function submit(event: SubmitEvent) {
    event.preventDefault();
    onassign(assignee || null, scope);
  }
</script>

<form onsubmit={submit}>
  <AssigneeSelect {persons} bind:value={assignee} />
  {#if row.is_recurring && row.draft.responsibility_id === null}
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
  <button>{t(locale, "save")}</button>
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

  fieldset label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
  }

  input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }
</style>
