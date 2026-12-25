<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import Field from "./Field.svelte";
  import {
    addCaredForPerson,
    editCaredForPerson,
    type CaredForPerson,
    type PersonProblem,
  } from "./members.ts";

  type Props = {
    /** Missing for a new person. */
    person?: CaredForPerson;
    /** Saved, or out of date: either way the page reads again. */
    onfinished: () => void;
    onclose: () => void;
  };

  let { person, onfinished, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  const problems: Record<PersonProblem, MessageKey> = {
    NameMissing: "nameMissing",
    BirthDateInFuture: "birthDateInFuture",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const before = { name: person?.name ?? "", date: person?.birth_date ?? "" };
  // svelte-ignore state_referenced_locally
  const personId = person?.person_id;
  let name = $state(before.name);
  let birthDate = $state(before.date);
  let problem = $state<PersonProblem | null>(null);
  let notSaved = $state(false);
  let busy = $state(false);

  const textOf = (key: PersonProblem) =>
    problem === key ? t(locale, problems[key]) : undefined;

  const hasChanges = () => name !== before.name || birthDate !== before.date;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = null;
    notSaved = false;
    leaving.asked = false;
    try {
      const draft = { name, birth_date: birthDate || null };
      const outcome = await (personId
        ? editCaredForPerson(personId, draft)
        : addCaredForPerson(draft));
      if (outcome.kind === "Invalid") problem = outcome.value;
      else onfinished();
    } catch {
      notSaved = true;
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={submit} oninput={() => (leaving.asked = false)}>
  <Field
    label={t(locale, "personName")}
    problem={textOf("NameMissing")}
    bind:value={name}
    autocomplete="off"
  />
  <Field
    label={t(locale, "birthDate")}
    problem={textOf("BirthDateInFuture")}
    bind:value={birthDate}
    type="date"
  />
  {#if notSaved}
    <p role="alert">{t(locale, "personNotSaved")}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  <button disabled={busy}>
    {t(locale, notSaved ? "tryAgain" : "save")}
  </button>
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>
