<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { greetingKey, pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import PageFrame from "./PageFrame.svelte";
  import SpikeLinks from "./SpikeLinks.svelte";
  import type { HouseholdSummary } from "./setup.ts";

  type AppInfo = { version: string; core_version: string };

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let info = $state<AppInfo | null>(null);

  $effect(() => {
    invoke<AppInfo>("app_info")
      .then((result) => (info = result))
      .catch(() => (info = null));
  });
</script>

<PageFrame title={t(locale, greetingKey(new Date()))}>
  <p>{household.household_name}: {household.member_names.join(", ")}</p>
  <p>{t(locale, "nothingToday")}</p>
  <button
    class="quiet"
    onclick={() => (current.page = { name: "private", household })}
  >
    {t(locale, "privateTitle")}
  </button>
  <button
    class="quiet"
    onclick={() => (current.page = { name: "pairing", household })}
  >
    {t(locale, "devicesTitle")}
  </button>

  <footer>
    {#if info}
      <p>{t(locale, "version")} {info.version}</p>
    {/if}
    <SpikeLinks />
  </footer>
</PageFrame>

<style>
  footer {
    margin-top: 3rem;
    font-size: 0.8rem;
    opacity: 0.75;
  }
</style>
