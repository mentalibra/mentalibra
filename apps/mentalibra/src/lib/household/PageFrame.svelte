<script lang="ts">
  import type { Snippet } from "svelte";
  import "#lib/theme.css";

  let { title, children }: { title: string; children: Snippet } = $props();
</script>

<main>
  <h1>{title}</h1>
  {@render children()}
</main>

<style>
  main {
    max-width: var(--content-width);
    margin: 0 auto;
    padding: var(--page-top, 3rem) 1.5rem 3rem;
    line-height: 1.5;
  }

  h1 {
    font-weight: 600;
    font-size: min(1.75rem, 9vw);
    line-height: 1.25;
    margin: 0 0 0.5rem;
    overflow-wrap: anywhere;
    /* Room for the actions of the app frame, if there is one. */
    padding-right: var(--actions-width, 0);
  }

  main :global(p) {
    margin: 0.5rem 0 0;
  }

  main :global(button) {
    font: inherit;
    font-weight: 600;
    min-height: var(--touch-size);
    margin: 1.75rem 0.75rem 0 0;
    max-width: calc(100% - 0.75rem);
    overflow-wrap: anywhere;
    padding: 0.6rem 1.4rem;
    border: 0;
    border-radius: var(--radius);
    color: var(--on-accent);
    background: var(--accent);
  }

  main :global(button.quiet) {
    color: inherit;
    background: transparent;
    border: 1px solid currentColor;
  }

  main :global(button:disabled) {
    opacity: 0.6;
  }

  main :global([role="alert"]) {
    margin-top: 1.25rem;
    padding-left: 0.8rem;
    border-left: 3px solid currentColor;
  }
</style>
