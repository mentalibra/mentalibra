<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, children }: { title: string; children: Snippet } = $props();
</script>

<main>
  <h1>{title}</h1>
  {@render children()}
</main>

<style>
  :root {
    font-family: system-ui, sans-serif;
    color: #1f2a2e;
    background: #f6f5f1;
  }

  main {
    max-width: 36rem;
    margin: 0 auto;
    padding: 3rem 1.5rem;
    line-height: 1.5;
  }

  h1 {
    font-weight: 600;
    font-size: 1.75rem;
    line-height: 1.25;
    margin: 0 0 0.5rem;
  }

  main :global(p) {
    margin: 0.5rem 0 0;
  }

  main :global(button) {
    font: inherit;
    font-weight: 600;
    min-height: 3rem;
    margin: 1.75rem 0.75rem 0 0;
    padding: 0.6rem 1.4rem;
    border: 0;
    border-radius: 0.4rem;
    color: #ffffff;
    background: #24515c;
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

  @media (prefers-color-scheme: dark) {
    :root {
      color: #e8eaea;
      background: #161a1c;
      color-scheme: dark;
    }

    main :global(button) {
      color: #10181a;
      background: #9fcdd8;
    }
  }
</style>
