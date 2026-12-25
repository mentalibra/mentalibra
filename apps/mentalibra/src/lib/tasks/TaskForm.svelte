<script lang="ts">
  import DiscardQuestion from "#lib/frame/DiscardQuestion.svelte";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { createTask, type PersonName, type TaskProblem } from "./tasks.ts";

  type Props = {
    persons: PersonName[];
    /** Begins as a private task. */
    startPrivate: boolean;
    onsaved: () => void;
    onclose: () => void;
  };

  let { persons, startPrivate, onsaved, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  const problems: Record<TaskProblem, MessageKey> = {
    TitleMissing: "taskTitleMissing",
    TitleTooLong: "taskTitleTooLong",
  };
  // The form keeps what it began with, whatever a sync brings meanwhile.
  // svelte-ignore state_referenced_locally
  const before = {
    assignee: persons.find((person) => person.is_me)?.person_id ?? "",
    isPrivate: startPrivate,
  };
  let title = $state("");
  let date = $state("");
  let time = $state("");
  let assignee = $state(before.assignee);
  let personIds = $state<string[]>([]);
  let isPrivate = $state(before.isPrivate);
  let problem = $state<TaskProblem | null>(null);
  let notSaved = $state(false);
  let needsPin = $state(false);
  let busy = $state(false);

  const hasChanges = () =>
    title !== "" ||
    date !== "" ||
    personIds.length > 0 ||
    assignee !== before.assignee ||
    isPrivate !== before.isPrivate;

  async function save() {
    if (busy) return;
    busy = true;
    problem = null;
    notSaved = false;
    needsPin = false;
    leaving.asked = false;
    try {
      const outcome = await createTask({
        title,
        visibility: isPrivate ? "Private" : "Shared",
        assignee: assignee || null,
        person_ids: $state.snapshot(personIds),
        due: date ? { date, time: time || null } : null,
      });
      if (outcome.kind === "Invalid") problem = outcome.value;
      else if (outcome.kind === "PrivateAreaLocked") needsPin = true;
      else onsaved();
    } catch {
      notSaved = true;
    } finally {
      busy = false;
    }
  }

  /** The PIN must not hide behind the tabs. */
  const show = (question: HTMLElement) =>
    question.scrollIntoView({ block: "nearest" });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void save();
  }
</script>

<form
  onsubmit={submit}
  oninput={() => {
    leaving.asked = false;
    needsPin = false;
    problem = null;
  }}
>
  <Field
    label={t(locale, "taskTitle")}
    problem={problem ? t(locale, problems[problem]) : undefined}
    bind:value={title}
    autocomplete="off"
  />
  <div class="due">
    <Field label={t(locale, "taskDate")} bind:value={date} type="date" />
    {#if date}
      <Field label={t(locale, "taskTime")} bind:value={time} type="time" />
    {/if}
  </div>
  <label class="choice">
    <input type="checkbox" bind:checked={isPrivate} />
    <span>
      {t(locale, "taskPrivate")}
      <small>{t(locale, "taskPrivateHint")}</small>
    </span>
  </label>
  {#if !isPrivate}
    <div class="assignee">
      <label for={`${id}-assignee`}>{t(locale, "taskAssignee")}</label>
      <select id={`${id}-assignee`} bind:value={assignee}>
        {#each persons.filter((person) => person.is_member) as member (member.person_id)}
          <option value={member.person_id}>
            {member.name}{member.is_me ? ` (${t(locale, "me")})` : ""}
          </option>
        {/each}
        <option value="">{t(locale, "nobodyYet")}</option>
      </select>
    </div>
  {/if}
  <fieldset>
    <legend>{t(locale, "taskPersons")}</legend>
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
  {#if notSaved}
    <p role="alert">{t(locale, "taskNotSaved")}</p>
  {/if}
  <DiscardQuestion {hasChanges} {onclose} />
  {#if !needsPin}
    <button disabled={busy}>
      {t(locale, notSaved ? "tryAgain" : "save")}
    </button>
  {/if}
  <button type="button" class="quiet" disabled={busy} onclick={onclose}>
    {t(locale, "cancel")}
  </button>
</form>
{#if needsPin}
  <div class="pin" {@attach show}>
    <p role="alert">{t(locale, "taskNeedsPin")}</p>
    <PrivatePinForm onopen={save} />
  </div>
{/if}

<style>
  .pin {
    scroll-margin-bottom: 7rem;
  }

  .due {
    display: flex;
    flex-wrap: wrap;
    gap: 0 1rem;
  }

  .due > :global(*) {
    flex: 1 1 9rem;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
  }

  form > .choice {
    margin-top: 1rem;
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

  .assignee {
    margin-top: 1rem;
  }

  .assignee label,
  legend {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
    padding: 0;
  }

  select {
    width: 100%;
    min-height: var(--touch-size);
    font: inherit;
    padding: 0.5rem 0.7rem;
    border: 1px solid #7c878b;
    border-radius: var(--radius);
    color: inherit;
    background: var(--ground);
  }

  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
  }
</style>
