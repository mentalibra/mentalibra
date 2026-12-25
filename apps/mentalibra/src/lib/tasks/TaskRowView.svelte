<script lang="ts">
  import type { Snippet } from "svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import { rhythmText } from "./rhythm.ts";
  import { dueText, type TaskRow } from "./tasks.ts";

  type Props = {
    row: TaskRow;
    /** Just completed. */
    crossedOut?: boolean;
    before?: Snippet;
    onedit?: () => void;
    children?: Snippet;
  };

  let { row, crossedOut = false, before, onedit, children }: Props = $props();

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
  const details = $derived(
    [
      doneText ?? dueText(locale, row, new Date()),
      !row.completion &&
        row.draft.due?.rhythm &&
        rhythmText(locale, row.draft.due.rhythm),
      row.is_private
        ? t(locale, "privateMark")
        : row.completion
          ? null
          : assigneeText,
      row.person_names.length > 0 &&
        t(locale, "taskFor").replace("{names}", () =>
          row.person_names.join(", "),
        ),
    ]
      .filter(Boolean)
      .join(" · "),
  );
</script>

<li>
  {@render before?.()}
  <div>
    {#if onedit}
      <button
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
  </div>
  {@render children?.()}
</li>

<style>
  li {
    display: flex;
    /* Large text needs the width for itself. */
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--line);
  }

  div {
    flex: 1 1 8rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  button {
    min-height: var(--touch-size);
    margin: 0;
    padding: 0;
    color: inherit;
    text-align: start;
    background: transparent;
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
