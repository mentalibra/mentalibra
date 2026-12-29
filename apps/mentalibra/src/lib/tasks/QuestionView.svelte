<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    answerTask,
    answerText,
    chooseAnswer,
    type Answer,
    type AnswerOutcome,
    type TaskRow,
  } from "./tasks.ts";

  type Props = {
    row: TaskRow;
    /** Reads the tasks again, whatever became of the answer. */
    onanswered: () => Promise<void> | void;
  };

  let { row, onanswered }: Props = $props();

  const locale = pickLocale(navigator.language);
  let isTyping = $state(false);
  let size = $state("");
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function save(answering: Promise<AnswerOutcome>) {
    busy = true;
    problem = null;
    try {
      const outcome = await answering;
      if (outcome.kind === "Invalid")
        problem =
          outcome.value === "ValueTooLong"
            ? "sizeValueTooLong"
            : "sizeValueMissing";
      else if (outcome.kind === "OutOfDate") problem = "questionOutdated";
      else if (outcome.kind === "Missing") problem = "taskMissing";
      if (outcome.kind !== "Invalid") await onanswered();
    } catch {
      problem = "taskNotSaved";
    } finally {
      busy = false;
    }
  }

  const answer = (answer: Answer) => save(answerTask(row, answer));
</script>

<div>
  {#if row.dispute}
    {@const { answers } = row.dispute}
    <p>{t(locale, "answersDiffer")}</p>
    {#each answers as given (given.device_id)}
      <button
        class="quiet"
        disabled={busy}
        onclick={() => save(chooseAnswer(row, given.device_id))}
      >
        {answerText(locale, given.answer)}
        <small>
          {given.answered_by ?? t(locale, "somebody")}{given.next_titles.length
            ? ` · ${t(locale, "answerLeadsTo").replace("{titles}", () => given.next_titles.join(", "))}`
            : ""}
        </small>
      </button>
    {/each}
  {:else if row.draft.question?.kind === "YesNo"}
    <button
      class="quiet"
      disabled={busy}
      onclick={() => answer({ kind: "Yes" })}
    >
      {t(locale, "answerYes")}
    </button>
    <button
      class="quiet"
      disabled={busy}
      onclick={() => answer({ kind: "No" })}
    >
      {t(locale, "answerNo")}
    </button>
  {:else if row.draft.question}
    {#if row.latest_size}
      <p>
        {t(locale, "latestSize").replace(
          "{value}",
          () => row.latest_size ?? "",
        )}
      </p>
    {/if}
    {#if isTyping}
      <form
        novalidate
        onsubmit={(event) => {
          event.preventDefault();
          void answer({ kind: "NewSize", value: size });
        }}
      >
        <Field
          label={t(locale, "newSize")}
          bind:value={size}
          autocomplete="off"
        />
        <button disabled={busy}>{t(locale, "save")}</button>
        <button type="button" class="quiet" onclick={() => (isTyping = false)}>
          {t(locale, "cancel")}
        </button>
      </form>
    {:else}
      <button
        class="quiet"
        disabled={busy}
        onclick={() => answer({ kind: "SizeFits" })}
      >
        {t(locale, "answerFits")}
      </button>
      <button class="quiet" disabled={busy} onclick={() => (isTyping = true)}>
        {t(locale, "answerNewSize")}
      </button>
    {/if}
  {/if}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
</div>

<style>
  div {
    flex-basis: 100%;
  }

  p {
    margin: 0.25rem 0 0.5rem;
  }

  button {
    margin: 0 0.5rem 0.5rem 0;
  }

  small {
    display: block;
    font-weight: 400;
  }
</style>
