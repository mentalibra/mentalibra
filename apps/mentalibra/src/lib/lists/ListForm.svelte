<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    copyList,
    createList,
    renameList,
    type ListKey,
    type ListKind,
    type ListProblem,
  } from "./lists.ts";

  type Props = {
    /** The list to rename or copy. Without it a new one is created. */
    list?: { key: ListKey; name: string };
    copies?: boolean;
    onsaved: (key: ListKey) => void;
    onclose: () => void;
  };

  let { list, copies = false, onsaved, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  const kinds: [ListKind, MessageKey, MessageKey][] = [
    ["Topic", "listTopic", "listTopicHint"],
    ["Shopping", "listShopping", "listShoppingHint"],
  ];
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const known = $state.snapshot(list);
  const problems: Record<ListProblem, MessageKey> = {
    NameMissing: "listNameMissing",
    TextMissing: "listNameMissing",
    TextTooLong: "textTooLong",
    TooManyItems: "listTooLongToCopy",
  };
  let name = $state(known?.name ?? "");
  let kind = $state<ListKind>("Topic");
  let isPrivate = $state(false);
  let problem = $state<ListProblem | null>(null);
  let failure = $state<"listNotSaved" | "listMissing" | null>(null);
  let needsPin = $state(false);
  let busy = $state(false);

  const hasChanges = () => name !== (known?.name ?? "") || isPrivate;

  async function save() {
    if (busy) return;
    busy = true;
    problem = null;
    failure = null;
    needsPin = false;
    leaving.asked = false;
    try {
      if (known) {
        const outcome = copies
          ? await copyList(known.key, name)
          : { value: known.key, ...(await renameList(known.key, name)) };
        if (outcome.kind === "Invalid") problem = outcome.value;
        else if (outcome.kind === "Missing") failure = "listMissing";
        else onsaved(outcome.value);
      } else {
        const visibility = isPrivate ? "Private" : "Shared";
        const outcome = await createList({ name, kind, visibility });
        if (outcome.kind === "Invalid") problem = outcome.value;
        else if (outcome.kind === "PrivateAreaLocked") needsPin = true;
        else onsaved(outcome.value);
      }
    } catch {
      failure = "listNotSaved";
    } finally {
      busy = false;
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void save();
  }
</script>

<form
  novalidate
  onsubmit={submit}
  oninput={() => {
    leaving.asked = false;
    needsPin = false;
    problem = null;
  }}
>
  <Field
    label={t(locale, "listName")}
    problem={problem ? t(locale, problems[problem]) : undefined}
    bind:value={name}
    autocomplete="off"
  />
  {#if !known}
    <fieldset>
      <legend>{t(locale, "listKind")}</legend>
      {#each kinds as [value, label, hint] (value)}
        <label>
          <input type="radio" {value} bind:group={kind} />
          <span>{t(locale, label)}<small>{t(locale, hint)}</small></span>
        </label>
      {/each}
    </fieldset>
    <label>
      <input type="checkbox" bind:checked={isPrivate} />
      <span>
        {t(locale, "taskPrivate")}
        <small>{t(locale, "listPrivateHint")}</small>
      </span>
    </label>
  {/if}
  {#if failure}
    <p role="alert">{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  {#if !needsPin}
    <button disabled={busy}>
      {t(locale, failure ? "tryAgain" : "save")}
    </button>
  {/if}
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>
{#if needsPin}
  <p role="alert">{t(locale, "listNeedsPin")}</p>
  <PrivatePinForm onopen={save} />
{/if}

<style>
  label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
    margin-top: 0.5rem;
  }

  input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.8;
  }

  legend {
    font-weight: 600;
    padding: 0;
  }

  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
  }
</style>
