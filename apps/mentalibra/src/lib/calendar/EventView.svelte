<script lang="ts">
  import type { Snippet } from "svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import { rhythmText } from "#lib/tasks/rhythm.ts";
  import {
    formatDay,
    reasonText,
    titleOf,
    type EventSummary,
  } from "./calendar.ts";

  type Props = {
    event: EventSummary;
    /** Everything about when it is on this day. */
    hours: string[];
    /** Opens the form. Without it the event is only shown. */
    onedit?: () => void;
    /** What can be done with it. */
    children?: Snippet;
  };

  let { event, hours, onedit, children }: Props = $props();

  const locale = pickLocale(navigator.language);

  const rhythm = $derived.by(() => {
    const { rhythm } = event.draft;
    if (!rhythm) return null;
    const text = rhythmText(locale, rhythm.rhythm);
    if (!rhythm.last_date) return text;
    const day = formatDay(locale, rhythm.last_date, { dateStyle: "medium" });
    return `${text} ${t(locale, "eventUntil").replace("{day}", () => day)}`;
  });
  const details = $derived(
    [
      ...hours,
      event.draft.place,
      event.person_names.join(", "),
      rhythm,
      event.draft.visibility === "BusyOnly" &&
        t(locale, "busyOnlyMark").replace("{reason}", () =>
          reasonText(locale, event.draft.busy_reason, event.draft.title),
        ),
      event.draft.visibility === "Private" && t(locale, "privateMark"),
      event.feed_name !== null &&
        t(locale, "fromFeed").replace("{name}", () => event.feed_name ?? ""),
    ].filter(Boolean),
  );
</script>

{#snippet text()}
  <strong>{titleOf(locale, event)}</strong>
  <span>{details.join(" · ")}</span>
{/snippet}

<div>
  {#if onedit}
    <button class="text" onclick={onedit}>{@render text()}</button>
  {:else}
    <p class="text">{@render text()}</p>
  {/if}
  {@render children?.()}
  {#if event.has_unknown_days}
    <small>{t(locale, "eventUnknownDays")}</small>
  {/if}
</div>

<style>
  div {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.5rem;
  }

  div .text {
    flex: 1 1 8rem;
    min-width: 0;
    max-width: none;
    min-height: var(--touch-size);
    margin: 0;
    padding: 0.4rem 0;
    color: inherit;
    text-align: start;
    background: transparent;
    overflow-wrap: anywhere;
  }

  strong {
    font-weight: 600;
  }

  span,
  small {
    display: block;
    font-weight: 400;
    font-size: 0.9em;
    opacity: 0.85;
  }

  small {
    flex-basis: 100%;
    padding-bottom: 0.4rem;
  }
</style>
