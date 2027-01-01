<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import type { PersonName } from "#lib/tasks/tasks.ts";
  import OwnerSelect from "./OwnerSelect.svelte";
  import {
    createResponsibility,
    editResponsibility,
    showResponsibility,
    type ResponsibilityInput,
    type ResponsibilityProblem,
  } from "./responsibilities.ts";

  type Props = {
    persons: PersonName[];
    /** Other members who can be asked. */
    askableIds: string[];
    /** What the form begins with. */
    draft: ResponsibilityInput;
    /** The one to change. Without it a new one is created. */
    responsibilityId?: string;
    onsaved: () => void;
    onclose: () => void;
  };

  let {
    persons,
    askableIds,
    draft,
    responsibilityId,
    onsaved,
    onclose,
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  const knowledgeId = $props.id();
  const problems: Record<ResponsibilityProblem, MessageKey> = {
    TitleMissing: "responsibilityTitleMissing",
    TitleTooLong: "taskTitleTooLong",
    KnowledgeTooLong: "knowledgeTooLong",
    FollowUpOutOfRange: "followUpDaysOutOfRange",
    // The form does not offer that.
    MentalibraCannotDo: "responsibilityNotSaved",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  let before = $state.snapshot(draft);
  let title = $state(before.title);
  let personIds = $state(before.person_ids);
  let remembering = $state(before.remembering);
  let doing = $state(before.doing);
  let knowledge = $state(before.knowledge);
  /** Missing while the field is empty. */
  let followUpDays = $state<number | null>(before.follow_up_days);
  let problem = $state<ResponsibilityProblem | null>(null);
  let failure = $state<
    | "responsibilityNotSaved"
    | "responsibilityMissing"
    | "responsibilityCannotAsk"
    | null
  >(null);
  /** What somebody else wrote while this form was open. */
  let newerKnowledge = $state<string | null>(null);
  let busy = $state(false);

  const owners = $derived(
    persons.filter(
      ({ person_id, is_me }) => is_me || askableIds.includes(person_id),
    ),
  );
  const asksSomebody = $derived(
    [remembering, doing].some(
      (owner) => owner.kind === "Member" && askableIds.includes(owner.value),
    ),
  );
  const input = $derived<ResponsibilityInput>({
    ...before,
    title,
    person_ids: personIds,
    remembering,
    doing,
    knowledge,
    // Out of range, so that it is not taken for an answer.
    follow_up_days: Number.isInteger(followUpDays) ? Number(followUpDays) : 0,
  });

  const written = () => JSON.stringify(input);
  const atFirst = written();
  const hasChanges = () => written() !== atFirst;

  /** Keeps what was typed, and shows what is there now. */
  async function showNewer(id: string) {
    const outcome = await showResponsibility(id);
    if (outcome.kind === "Missing") {
      failure = "responsibilityMissing";
      return;
    }
    newerKnowledge = outcome.value.draft.knowledge;
    before = { ...before, knowledge: newerKnowledge };
  }

  async function save() {
    if (busy) return;
    busy = true;
    problem = null;
    failure = null;
    leaving.asked = false;
    try {
      const after = $state.snapshot(input);
      const outcome = responsibilityId
        ? await editResponsibility(responsibilityId, before, after)
        : await createResponsibility(after);
      if (outcome.kind === "Invalid") problem = outcome.value;
      else if (outcome.kind === "Missing") failure = "responsibilityMissing";
      else if (outcome.kind === "CannotAsk")
        failure = "responsibilityCannotAsk";
      else if (outcome.kind === "Outdated" && responsibilityId)
        await showNewer(responsibilityId);
      else onsaved();
    } catch {
      failure = "responsibilityNotSaved";
    } finally {
      busy = false;
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void save();
  }

  /** What is wrong must not hide behind the tabs. */
  const show = (message: HTMLElement) =>
    message.scrollIntoView({ block: "nearest" });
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
    label={t(locale, "responsibilityName")}
    problem={problem?.startsWith("Title")
      ? t(locale, problems[problem])
      : undefined}
    bind:value={title}
    autocomplete="off"
  />
  {#if !responsibilityId}
    <OwnerSelect
      label="whoRemembers"
      members={owners}
      canBeMentalibra={true}
      bind:value={remembering}
    />
    <OwnerSelect
      label="whoDoes"
      members={owners}
      canBeMentalibra={false}
      bind:value={doing}
    />
    {#if asksSomebody}
      <p class="hint">{t(locale, "responsibilityAsksFirst")}</p>
    {/if}
  {/if}
  <fieldset>
    <legend>{t(locale, "taskPersons")}</legend>
    <div class="choices">
      {#each persons as person (person.person_id)}
        <label>
          <input
            type="checkbox"
            value={person.person_id}
            bind:group={personIds}
          />
          <span>{person.name}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  <label class="knowledge" for={knowledgeId}>{t(locale, "knowledge")}</label>
  <textarea id={knowledgeId} rows="6" bind:value={knowledge}></textarea>
  <p class="hint">{t(locale, "knowledgeHint")}</p>
  {#if newerKnowledge !== null}
    <div role="alert" {@attach show}>
      <p>{t(locale, "knowledgeOutdated")}</p>
      <blockquote>{newerKnowledge}</blockquote>
    </div>
  {/if}
  <Field
    label={t(locale, "followUpDays")}
    problem={problem === "FollowUpOutOfRange"
      ? t(locale, problems[problem])
      : undefined}
    type="number"
    inputmode="numeric"
    min="1"
    max="30"
    bind:value={followUpDays}
  />
  <p class="hint">{t(locale, "followUpDaysHint")}</p>
  {#if problem && !problem.startsWith("Title") && problem !== "FollowUpOutOfRange"}
    <p role="alert" class="message" {@attach show}>
      {t(locale, problems[problem])}
    </p>
  {/if}
  {#if failure}
    <p role="alert" class="message" {@attach show}>{t(locale, failure)}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  {#if failure !== "responsibilityMissing"}
    <button disabled={busy}>{t(locale, "save")}</button>
  {/if}
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>

<style>
  fieldset {
    margin: 1.5rem 0 0;
    padding: 0;
    border: 0;
  }

  legend,
  .knowledge {
    font-weight: 600;
    padding: 0;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1.25rem;
  }

  .choices label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--touch-size);
  }

  .choices input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  .knowledge {
    display: block;
    margin: 1.25rem 0 0.4rem;
  }

  textarea {
    display: block;
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 0.7rem;
    border: 1px solid var(--field-line);
    border-radius: 0.4rem;
    background: transparent;
    color: inherit;
    resize: vertical;
  }

  blockquote {
    margin: 0.5rem 0;
    padding-left: 0.75rem;
    border-left: 3px solid var(--line);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .hint {
    margin-top: 0.5rem;
    font-size: 0.9em;
  }

  .message {
    scroll-margin-bottom: 7rem;
  }
</style>
