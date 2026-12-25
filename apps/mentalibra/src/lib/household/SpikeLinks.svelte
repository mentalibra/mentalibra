<script lang="ts">
  import { resolve } from "$app/paths";
  import { pickLocale, t } from "#lib/i18n.ts";

  // Test pages of the M0 spikes, never in a stable release. Shown on the first
  // page too, so a spike test needs no household (Björn, 2026-12-19).
  const locale = pickLocale(navigator.language);
</script>

{#if __TEST_BUILD__}
  <p class="spikes">
    <span>{t(locale, "spikeTests")}:</span>
    <a href={resolve("/sync-test")}>{t(locale, "syncTest")}</a>
    <a href={resolve("/reminder-test")}>{t(locale, "reminderTest")}</a>
    <a href={resolve("/wake-test")}>{t(locale, "wakeTest")}</a>
    <a href={resolve("/scan-test")}>{t(locale, "scanTest")}</a>
    <a href={resolve("/ai-test")}>{t(locale, "aiTest")}</a>
  </p>
{/if}

<style>
  .spikes {
    margin-top: 3rem;
    font-size: 0.8rem;
    opacity: 0.75;
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.75rem;
  }

  a {
    color: inherit;
  }
</style>
