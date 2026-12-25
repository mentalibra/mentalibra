<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import ItemFields from "./ItemFields.svelte";
  import {
    editListItem,
    type ItemInput,
    type ItemRow,
    type ListKind,
    type ListProblem,
  } from "./lists.ts";

  type Props = {
    row: ItemRow;
    kind: ListKind;
    knownStores: string[];
    onsaved: () => void;
    onclose: () => void;
    /** Leads to the form of a task. */
    ontask: () => void;
  };

  let { row, kind, knownStores, onsaved, onclose, ontask }: Props = $props();

  const locale = pickLocale(navigator.language);
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const { key, draft: before } = $state.snapshot(row);
  let text = $state(before.text);
  let store = $state(before.store ?? "");
  let urgency = $state(before.urgency);
  let problem = $state<ListProblem | null>(null);
  let failure = $state<"listNotSaved" | "itemMissing" | null>(null);
  let busy = $state(false);

  const after = $derived<ItemInput>({ text, store: store || null, urgency });
  const hasChanges = () => JSON.stringify(after) !== JSON.stringify(before);
  const problemText = $derived(
    problem
      ? t(locale, problem === "TextMissing" ? "itemTextMissing" : "textTooLong")
      : undefined,
  );
  const isStoreProblem = $derived(
    problem === "TextTooLong" && store.length > text.length,
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = null;
    failure = null;
    leaving.asked = false;
    try {
      const outcome = await editListItem(key, before, $state.snapshot(after));
      if (outcome.kind === "Invalid") problem = outcome.value;
      else if (outcome.kind === "Missing") failure = "itemMissing";
      else onsaved();
    } catch {
      failure = "listNotSaved";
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
  <Field
    label={t(locale, "itemText")}
    problem={isStoreProblem ? undefined : problemText}
    bind:value={text}
    autocomplete="off"
  />
  {#if kind === "Shopping"}
    <ItemFields
      {knownStores}
      problem={isStoreProblem ? problemText : undefined}
      bind:store
      bind:urgency
    />
  {/if}
  {#if failure}
    <p role="alert">{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  <button disabled={busy}>{t(locale, "save")}</button>
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
  <button type="button" class="quiet" disabled={busy} onclick={ontask}>
    {t(locale, "turnIntoTask")}
  </button>
</form>
