<script lang="ts">
  import type { Snippet } from "svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import type { ItemRow } from "./lists.ts";

  type Props = {
    row: ItemRow;
    checked: boolean;
    /** Missing where the checkbox makes no sense. */
    oncheck?: () => void;
    onedit?: () => void;
    /** Left out where the heading says it. */
    showsStore?: boolean;
    showsList?: boolean;
    children?: Snippet;
  };

  let {
    row,
    checked,
    oncheck,
    onedit,
    showsStore = true,
    showsList = false,
    children,
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  const text = $derived(row.draft.text);
  const details = $derived(
    [
      row.draft.urgency === "Soon" && t(locale, "urgencySoon"),
      row.draft.urgency === "SomeTime" && t(locale, "urgencySomeTime"),
      showsStore && row.draft.store,
      showsList && row.list_name,
      showsList && row.key.is_private && t(locale, "privateMark"),
    ]
      .filter(Boolean)
      .join(" · "),
  );
</script>

<li>
  {#if oncheck}
    <button
      class="icon check"
      role="checkbox"
      aria-checked={checked}
      aria-label={text}
      onclick={oncheck}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="12" cy="12" r="9" />
        {#if checked}<path d="M8 12.5l3 3l5-6" />{/if}
      </svg>
    </button>
  {/if}
  <div>
    {#if onedit && !checked}
      <button
        class="text"
        aria-label={t(locale, "editTask").replace("{title}", () => text)}
        onclick={onedit}
      >
        <strong>{text}</strong>
      </button>
    {:else}
      <strong class:checked>{text}</strong>
    {/if}
    {#if details}<span class="details">{details}</span>{/if}
  </div>
  {@render children?.()}
</li>

<style>
  li {
    display: flex;
    /* Large text needs the width for itself. */
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.5rem;
    padding: 0.35rem 0;
    border-bottom: 1px solid var(--line);
  }

  div {
    flex: 1 1 8rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .text {
    width: 100%;
    margin: 0;
    padding: 0;
    color: inherit;
    text-align: start;
    background: transparent;
  }

  strong {
    font-weight: 600;
  }

  .checked {
    text-decoration: line-through;
    opacity: 0.7;
  }

  .details {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }

  .check {
    margin-left: -0.8rem;
  }

  li > :global(button) {
    flex: 0 1 auto;
    overflow-wrap: anywhere;
    margin-top: 0;
    margin-bottom: 0;
    margin-right: 0;
  }

  li :global(.icon) {
    flex: none;
    width: var(--touch-size);
    padding: 0;
    color: inherit;
    background: transparent;
  }

  li :global(svg) {
    display: block;
    width: 1.4rem;
    height: 1.4rem;
    margin: auto;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
