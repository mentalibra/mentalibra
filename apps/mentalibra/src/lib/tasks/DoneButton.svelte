<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";

  type Props = { title: string; isDone: boolean; onclick: () => void };

  let { title, isDone, onclick }: Props = $props();

  const locale = pickLocale(navigator.language);
</script>

<button
  class="done"
  role="checkbox"
  aria-checked={isDone}
  aria-label={t(locale, "completeTask").replace("{title}", () => title)}
  {onclick}
>
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <circle cx="12" cy="12" r="9" />
    {#if isDone}<path d="M8 12.5l3 3l5-6" />{/if}
  </svg>
</button>

<style>
  .done {
    flex: none;
    width: var(--touch-size);
    margin: 0 0 0 -0.8rem;
    padding: 0;
    color: var(--accent);
    background: transparent;
  }

  [aria-checked="true"] circle {
    fill: var(--accent);
  }

  [aria-checked="true"] path {
    stroke: var(--on-accent);
  }

  svg {
    display: block;
    width: 1.6rem;
    height: 1.6rem;
    margin: auto;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
