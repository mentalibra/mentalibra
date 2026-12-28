<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import { noteAutostartReason } from "#lib/settings/autostart.ts";
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import type { PersonName } from "#lib/tasks/tasks.ts";
  import {
    previewFeed,
    previewText,
    saveFeed,
    serverProblemText,
    type FeedProblem,
    type FeedSummary,
    type PreviewFeedOutcome,
  } from "./feeds.ts";

  type Props = {
    persons: PersonName[];
    /** Missing for a new one. */
    feed?: FeedSummary;
    onsaved: () => void;
    onclose: () => void;
  };

  let { persons, feed, onsaved, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  const problems: Record<FeedProblem, MessageKey> = {
    NameMissing: "feedNameMissing",
    NameTooLong: "feedNameTooLong",
    AddressNotAllowed: "serverAddressNotAllowed",
    AlreadyThere: "feedAlreadyThere",
    TooMany: "feedTooMany",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const before = {
    feed_id: feed?.feed_id ?? null,
    name: feed?.name ?? "",
    url: "",
    person_ids: feed?.person_ids ?? [],
    is_reminding: feed?.is_reminding ?? false,
  };
  let url = $state("");
  let name = $state(before.name);
  let personIds = $state([...before.person_ids]);
  let isReminding = $state(before.is_reminding);
  /** What the link leads to, as long as it is the same link. */
  let preview = $state.raw<{
    url: string;
    outcome: PreviewFeedOutcome;
  } | null>(null);
  let problem = $state<FeedProblem | null>(null);
  let failure = $state<MessageKey | null>(null);
  let busy = $state(false);

  const draft = $derived({
    feed_id: before.feed_id,
    name,
    url: url.trim(),
    person_ids: personIds,
    is_reminding: isReminding,
  });
  const outcome = $derived(
    preview?.url === draft.url ? preview.outcome : undefined,
  );
  /** An existing feed keeps its link if there is no new one. */
  const needsPreview = $derived(
    outcome?.kind !== "Readable" && !(before.feed_id && !draft.url),
  );
  const hasChanges = () => JSON.stringify(draft) !== JSON.stringify(before);

  async function look() {
    const asked = draft.url;
    const answer = await previewFeed(asked);
    preview = { url: asked, outcome: answer };
    if (answer.kind === "Readable" && !name.trim()) {
      name = answer.value.suggested_name ?? "";
    }
  }

  async function save() {
    const outcome = await saveFeed($state.snapshot(draft));
    if (outcome.kind === "Saved") {
      noteAutostartReason();
      onsaved();
    } else if (outcome.kind === "Invalid") problem = outcome.value;
    else failure = "feedMissing";
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = null;
    failure = null;
    leaving.asked = false;
    try {
      await (needsPreview ? look() : save());
    } catch {
      failure = "feedNotSaved";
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
    label={t(locale, before.feed_id ? "feedNewLink" : "feedLink")}
    bind:value={url}
    type="url"
    inputmode="url"
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    placeholder="https://"
    problem={outcome?.kind === "Problem"
      ? serverProblemText(locale, outcome.value)
      : undefined}
  />
  <p class="hint">
    {t(locale, before.feed_id ? "feedNewLinkHint" : "feedLinkHint")}
  </p>
  {#if outcome?.kind === "Readable"}
    <p role="status">{previewText(locale, outcome.value)}</p>
  {/if}
  {#if !needsPreview}
    <Field
      label={t(locale, "feedName")}
      bind:value={name}
      autocomplete="off"
      problem={problem === "NameMissing" || problem === "NameTooLong"
        ? t(locale, problems[problem])
        : undefined}
    />
    <fieldset>
      <legend>{t(locale, "eventPersons")}</legend>
      {#each persons as person (person.person_id)}
        <label class="choice">
          <input
            type="checkbox"
            value={person.person_id}
            bind:group={personIds}
          />
          <span>{person.name}</span>
        </label>
      {/each}
    </fieldset>
    <label class="choice">
      <input type="checkbox" bind:checked={isReminding} />
      <span>
        {t(locale, "feedReminds")}
        <small>{t(locale, "feedRemindsHint")}</small>
      </span>
    </label>
  {/if}
  {#if problem && problem !== "NameMissing" && problem !== "NameTooLong"}
    <p role="alert">{t(locale, problems[problem])}</p>
  {/if}
  {#if failure}
    <p role="alert">{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  <button disabled={busy || (needsPreview && !draft.url)}>
    {#if needsPreview}
      {t(locale, busy ? "feedLooking" : "feedLook")}
    {:else}
      {t(locale, before.feed_id ? "save" : "feedSubscribe")}
    {/if}
  </button>
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>

<style>
  .hint {
    font-size: 0.9em;
    opacity: 0.85;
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

  .choice {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
  }

  .choice input {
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
</style>
