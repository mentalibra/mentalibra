<script lang="ts">
  import type { Snippet } from "svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/theme.css";
  import { tabs, type FramedPageName, type Tab } from "./navigation.ts";

  type Props = {
    page: FramedPageName;
    privateOpen: boolean;
    onopen: (page: FramedPageName) => void;
    onlock: () => void;
    children: Snippet;
  };

  let { page, privateOpen, onopen, onlock, children }: Props = $props();

  const locale = pickLocale(navigator.language);
  const labels: Record<Tab, MessageKey> = {
    today: "todayTab",
    tasks: "tasksTitle",
    calendar: "calendarTitle",
    lists: "listsTitle",
  };
  const icons: Record<Tab, string> = {
    today:
      "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.4 1.4M17.6 17.6L19 19M5 19l1.4-1.4M17.6 6.4L19 5",
    tasks: "M4 4h16v16H4zM8 12l3 3l5-6",
    calendar: "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4",
    lists: "M9 6h11M9 12h11M9 18h11M4 6h1M4 12h1M4 18h1",
  };
  const lockBody = "M5 11h14v9H5z";
  const lockLabel = $derived(
    t(locale, privateOpen ? "lockPrivateNow" : "openPrivateArea"),
  );
</script>

{#snippet icon(path: string)}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d={path} /></svg>
{/snippet}

<div class="frame">
  <nav aria-label={t(locale, "mainPages")}>
    {#each tabs as tab (tab)}
      <button
        aria-current={page === tab ? "page" : undefined}
        onclick={() => onopen(tab)}
      >
        {@render icon(icons[tab])}
        <span>{t(locale, labels[tab])}</span>
      </button>
    {/each}
  </nav>

  <div class="actions">
    <button
      aria-label={lockLabel}
      title={lockLabel}
      onclick={() => (privateOpen ? onlock() : onopen("private"))}
    >
      {@render icon(
        `${lockBody}M8 11V7a4 4 0 0 1 ${privateOpen ? "7.5-2" : "8 0v4"}`,
      )}
    </button>
    <button
      aria-label={t(locale, "moreTitle")}
      title={t(locale, "moreTitle")}
      aria-current={page === "more" ? "page" : undefined}
      onclick={() => onopen("more")}
    >
      {@render icon("M5 12h.01M12 12h.01M19 12h.01")}
    </button>
  </div>

  {#key page}
    <div class="content">{@render children()}</div>
  {/key}
</div>

<style>
  .frame {
    --actions-width: calc(2 * var(--touch-size));
    --page-top: 1.4rem;

    position: relative;
    max-width: var(--content-width);
    margin: 0 auto;
    padding: env(safe-area-inset-top) env(safe-area-inset-right)
      calc(var(--touch-size) + 2 * var(--space) + env(safe-area-inset-bottom))
      env(safe-area-inset-left);
  }

  .content {
    animation: appear 120ms ease-out;
  }

  @keyframes appear {
    from {
      opacity: 0;
    }
  }

  button {
    font: inherit;
    color: inherit;
    background: transparent;
    border: 0;
    min-width: var(--touch-size);
    min-height: var(--touch-size);
    border-radius: var(--radius);
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  svg {
    width: 1.5rem;
    height: 1.5rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.75;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .actions {
    position: absolute;
    z-index: 1;
    color: var(--on-sky);
    top: calc(env(safe-area-inset-top) + var(--space));
    right: calc(env(safe-area-inset-right) + var(--space) / 2);
    display: flex;
  }

  .actions svg {
    stroke-width: 2.25;
    display: block;
    margin: 0 auto;
  }

  nav {
    position: fixed;
    z-index: 1;
    inset: auto 0 0;
    display: flex;
    padding-bottom: env(safe-area-inset-bottom);
    background: var(--raised);
    border-radius: 1.5rem 1.5rem 0 0;
    box-shadow: 0 -2px 16px rgb(80 40 60 / 10%);
  }

  nav button {
    flex: 1 1 0;
    min-width: 0;
    padding: 0.4rem 0.2rem;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.15rem;
    font-size: 0.8rem;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }

  nav button[aria-current] {
    color: var(--accent);
    font-weight: 700;
  }

  nav button[aria-current] svg {
    stroke-width: 2.25;
    padding: 0.15rem 0.9rem;
    border-radius: 1rem;
    background: var(--soft);
  }

  @media (min-width: 48rem) {
    .frame {
      --side-width: 12rem;

      max-width: none;
      padding-left: calc(var(--side-width) + env(safe-area-inset-left));
      padding-bottom: var(--space);
    }

    .content {
      max-width: var(--content-width);
      margin: 0 auto;
    }

    nav {
      inset: 0 auto 0 0;
      width: var(--side-width);
      box-sizing: border-box;
      flex-direction: column;
      gap: 0.25rem;
      padding: calc(env(safe-area-inset-top) + 2rem) 0.75rem var(--space);
      border-radius: 0 1.5rem 1.5rem 0;
    }

    nav button {
      flex: none;
      flex-direction: row;
      gap: 0.75rem;
      padding: 0 0.75rem;
      font-size: 1rem;
    }

    nav button[aria-current] {
      background: var(--soft);
    }

    nav button[aria-current] svg {
      padding: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .content {
      animation: none;
    }
  }

  @media print {
    nav,
    .actions {
      display: none;
    }

    /* The whole width of the paper. */
    .frame,
    .content {
      max-width: none;
      padding: 0;
    }
  }
</style>
