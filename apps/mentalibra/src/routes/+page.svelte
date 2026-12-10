<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { greeting } from "$lib/greeting";

  type AppInfo = { version: string; core_version: string };

  let info = $state<AppInfo | null>(null);

  $effect(() => {
    invoke<AppInfo>("app_info")
      .then((result) => (info = result))
      .catch(() => (info = null));
  });
</script>

<main>
  <h1>{greeting(new Date())}</h1>
  <p class="lead">Heute ist nichts zu tun. Mentalibra entsteht gerade.</p>

  {#if info}
    <p class="meta">Version {info.version}</p>
  {/if}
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
  }

  h1 {
    font-weight: 600;
    font-size: 1.75rem;
    margin: 0 0 0.5rem;
  }

  .lead {
    font-size: 1.05rem;
    line-height: 1.5;
    margin: 0;
  }

  .meta {
    margin-top: 3rem;
    font-size: 0.8rem;
    color: #6b7579;
  }

  @media (prefers-color-scheme: dark) {
    :root {
      color: #e8eaea;
      background: #161a1c;
    }

    .meta {
      color: #8d9699;
    }
  }
</style>
