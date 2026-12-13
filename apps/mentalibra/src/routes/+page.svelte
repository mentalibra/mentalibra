<script lang="ts">
  import { resolve } from "$app/paths";
  import { invoke } from "@tauri-apps/api/core";
  import { greetingKey, pickLocale, t } from "#lib/i18n.ts";

  type AppInfo = { version: string; core_version: string };

  const locale = pickLocale(navigator.language);
  let info = $state<AppInfo | null>(null);

  $effect(() => {
    // Marker for the Android smoke test in CI (scripts/android-smoke-test.sh).
    console.info("mentalibra:start-screen-rendered");

    invoke<AppInfo>("app_info")
      .then((result) => (info = result))
      .catch(() => (info = null));
  });
</script>

<main>
  <h1>{t(locale, greetingKey(new Date()))}</h1>
  <p class="lead">{t(locale, "nothingToday")}</p>

  {#if info}
    <p class="meta">{t(locale, "version")} {info.version}</p>
  {/if}
  <p class="meta">
    <a href={resolve("sync-test")}>{t(locale, "syncTest")}</a>
    <a href={resolve("reminder-test")}>{t(locale, "reminderTest")}</a>
    <a href={resolve("wake-test")}>{t(locale, "wakeTest")}</a>
    <a href={resolve("scan-test")}>{t(locale, "scanTest")}</a>
  </p>

  <p class="meta">
    <a href={resolve("ai-test")}>{t(locale, "aiTest")}</a>
  </p>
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

  .meta a {
    color: inherit;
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
