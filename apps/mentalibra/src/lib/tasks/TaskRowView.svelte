<script lang="ts">
  import type { Snippet } from "svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import type { ListKey } from "#lib/lists/lists.ts";
  import NotesView from "./NotesView.svelte";
  import { rhythmText } from "./rhythm.ts";
  import QuestionView from "./QuestionView.svelte";
  import TaskOfferView from "./TaskOfferView.svelte";
  import { answerText, dueText, isQuestion, type TaskRow } from "./tasks.ts";

  type Props = {
    row: TaskRow;
    /** Just completed. */
    crossedOut?: boolean;
    before?: Snippet;
    onedit?: () => void;
    /** Somebody was led here to see it. */
    isWanted?: boolean;
    onopenlist?: (list: ListKey) => void;
    /** Shows the offer, so that it can be answered here. */
    onoffer?: () => void;
    /** Shows the answers, and reads the tasks again after one. */
    onanswered?: () => Promise<void> | void;
    children?: Snippet;
  };

  let {
    row,
    crossedOut = false,
    before,
    onedit,
    isWanted = false,
    onopenlist,
    onoffer,
    onanswered,
    children,
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  const doneText = $derived.by(() => {
    if (!row.completion) return null;
    const { on, completed_by: name } = row.completion;
    const day = dueText(locale, { date: on, time: null }, new Date()) ?? "";
    return t(locale, name ? "doneOnBy" : "doneOn")
      .replace("{day}", () => day)
      .replace("{name}", () => name ?? "");
  });
  const assigneeText = $derived.by(() => {
    const name = row.assignee_name ?? t(locale, "nobodyYet");
    return row.is_substituted
      ? t(locale, "onlyThisTimeBy").replace("{name}", () => name)
      : name;
  });
  const asked = $derived(row.offer?.other_name ?? t(locale, "somebody"));
  const isWaiting = $derived(
    !onoffer &&
      row.offer?.kind === "WaitingForOther" &&
      row.offer.refusal === null,
  );
  const details = $derived(
    [
      row.completion?.answer && answerText(locale, row.completion.answer),
      doneText ?? dueText(locale, row, new Date()),
      !row.completion &&
        row.draft.due?.rhythm &&
        rhythmText(locale, row.draft.due.rhythm),
      row.is_private
        ? t(locale, "privateMark")
        : row.completion
          ? null
          : assigneeText,
      isWaiting &&
        t(
          locale,
          row.offer?.is_unanswered ? "offerPendingLong" : "offerPending",
        ).replace("{name}", () => asked),
      row.person_names.length > 0 &&
        t(locale, "taskFor").replace("{names}", () =>
          row.person_names.join(", "),
        ),
    ]
      .filter(Boolean)
      .join(" · "),
  );

  const show = (row: HTMLElement) => row.scrollIntoView({ block: "center" });
</script>

<li class:isWanted {@attach isWanted && show}>
  {@render before?.()}
  <div>
    {#if onedit}
      <button
        class="text"
        aria-label={t(locale, "editTask").replace("{title}", () => row.title)}
        onclick={onedit}
      >
        <strong>{row.title}</strong>
      </button>
    {:else}
      <strong class:crossedOut>{row.title}</strong>
    {/if}
    <span>{details}</span>
    {#if row.has_unreadable_due}
      <span>{t(locale, "unreadableDue")}</span>
    {/if}
    {#if row.list}
      {@const { key, name } = row.list}
      <button class="text list" onclick={() => onopenlist?.(key)}>
        {t(locale, "taskFromListNamed").replace("{name}", () => name)}
      </button>
    {/if}
    {#if row.draft.notes}
      <NotesView notes={row.draft.notes} />
    {/if}
  </div>
  {#if row.has_unreadable_question && !row.completion}
    <span>{t(locale, "unreadableQuestion")}</span>
  {:else if onanswered && isQuestion(row) && !row.completion}
    <QuestionView {row} {onanswered} />
  {/if}
  {@render children?.()}
  {#if onoffer && row.offer}
    <div class="offer">
      {#key row.offer.offer_id}
        <TaskOfferView {row} offer={row.offer} onchanged={onoffer} />
      {/key}
    </div>
  {/if}
</li>

<style>
  li {
    display: flex;
    /* Large text needs the width for itself. */
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--line);
  }

  div {
    flex: 1 1 8rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .offer {
    flex-basis: 100%;
  }

  .text {
    min-height: var(--touch-size);
    margin: 0;
    padding: 0;
    color: inherit;
    text-align: start;
    background: transparent;
  }

  .list {
    font-size: 0.9em;
    font-weight: 400;
    text-decoration: underline;
  }

  .isWanted {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  strong {
    font-weight: 600;
  }

  .crossedOut {
    text-decoration: line-through;
    opacity: 0.7;
  }

  span {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }

  li > :global(button) {
    flex: none;
    margin: 0;
  }
</style>
