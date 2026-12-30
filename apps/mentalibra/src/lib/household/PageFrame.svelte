<script lang="ts">
  import type { Snippet } from "svelte";
  import "#lib/theme.css";

  type Props = {
    title: string;
    /** One line under the title. */
    lead?: string;
    children: Snippet;
  };

  let { title, lead, children }: Props = $props();
</script>

<main>
  <header>
    <svg viewBox="0 0 200 120" aria-hidden="true">
      <circle class="third" cx="186" cy="112" r="62" />
      <circle class="second" cx="128" cy="126" r="46" />
      <circle class="first" cx="158" cy="86" r="34" />
    </svg>
    <h1>{title}</h1>
    {#if lead}<p>{lead}</p>{/if}
  </header>
  <div class="page">{@render children()}</div>
</main>

<style>
  main {
    max-width: var(--content-width);
    margin: 0 auto;
    line-height: 1.5;
  }

  header {
    position: relative;
    overflow: hidden;
    padding: var(--page-top, 3rem) 1.25rem 3.25rem;
    color: var(--on-sky);
    background: var(--sky);
  }

  header svg {
    position: absolute;
    right: 0;
    bottom: 0.5rem;
    height: 5.5rem;
  }

  .first {
    fill: var(--light-1);
  }

  .second {
    fill: var(--light-2);
  }

  .third {
    fill: var(--light-3);
  }

  h1 {
    position: relative;
    font-weight: 700;
    font-size: min(2rem, 9vw);
    line-height: 1.15;
    letter-spacing: -0.02em;
    margin: 0;
    overflow-wrap: anywhere;
    /* Room for the actions of the app frame, if there is one. */
    padding-right: var(--actions-width, 0);
  }

  header p {
    position: relative;
    margin: 0.35rem 0 0;
    max-width: 62%;
    font-weight: 500;
  }

  /* Lies on the top of the page like a sheet and holds everything. */
  .page {
    position: relative;
    margin-top: -1.75rem;
    padding: 1.25rem 1.25rem 3rem;
    border-radius: 1.75rem 1.75rem 0 0;
    background: var(--ground);
  }

  @media (min-width: 48rem) {
    header {
      margin-top: var(--space);
      border-radius: 1.75rem 1.75rem 0 0;
    }
  }

  main :global(p) {
    margin: 0.5rem 0 0;
  }

  main .page :global(h2) {
    font-weight: 700;
    font-size: 1.2rem;
    letter-spacing: -0.01em;
  }

  /* What belongs together lies on one card. */
  main .page :global(:is(ul:not(.routines), ol.card)) {
    margin-top: 0.6rem;
    padding: 0.25rem 1.1rem;
    border-radius: var(--radius-card);
    background: var(--raised);
  }

  main .page :global(button + ul) {
    margin-top: 1.25rem;
  }

  main .page :global(:is(ul, ol.card) > li:last-child) {
    border-bottom: 0;
  }

  main :global(button) {
    font: inherit;
    font-weight: 700;
    min-height: var(--touch-size);
    margin: 1.75rem 0.75rem 0 0;
    max-width: calc(100% - 0.75rem);
    overflow-wrap: anywhere;
    padding: 0.6rem 1.4rem;
    border: 0;
    border-radius: 1.5rem;
    color: var(--on-main);
    background: var(--main);
  }

  main :global(button.quiet) {
    color: inherit;
    background: var(--soft);
    border: 0;
  }

  main :global(button:focus-visible) {
    outline: 3px solid var(--accent);
    outline-offset: 2px;
  }

  main :global(button:disabled) {
    opacity: 0.6;
  }

  main :global([role="alert"]) {
    margin-top: 1.25rem;
    padding: 0.75rem 1rem;
    border-radius: var(--radius);
    background: var(--soft);
  }

  @media print {
    header {
      padding: 0;
      color: inherit;
      background: none;
    }

    header svg {
      display: none;
    }

    .page {
      margin: 0;
      padding: 0;
      background: none;
    }
  }
</style>
