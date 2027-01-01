<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import SpikeLinks from "#lib/household/SpikeLinks.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { showWakeSettings } from "#lib/settings/wake.ts";
  import type { FramedPageName } from "./navigation.ts";

  type AppInfo = { version: string; core_version: string };

  let { onopen }: { onopen: (page: FramedPageName) => void } = $props();

  const locale = pickLocale(navigator.language);
  const wakeEntries: [FramedPageName, MessageKey][] = [["wake", "wakeTitle"]];
  /** Nobody has to wake a computer. */
  let canBeWoken = $state(false);
  const entries = $derived<[FramedPageName, MessageKey][]>([
    ["responsibilities", "responsibilitiesTitle"],
    ["routines", "routinesTitle"],
    ["weekPlan", "weekPlanTitle"],
    ["birthdays", "birthdaysTitle"],
    ["sizes", "sizesTitle"],
    ["household", "householdTitle"],
    ["pairing", "devicesTitle"],
    ["private", "privateTitle"],
    ["vault", "vaultTitle"],
    ["newSheet", "newSheet"],
    ["backup", "backupTitle"],
    ["feeds", "feedsTitle"],
    ["background", "backgroundTitle"],
    ...(canBeWoken ? wakeEntries : []),
    ["settings", "settingsTitle"],
  ]);
  let info = $state<AppInfo | null>(null);

  $effect(() => {
    invoke<AppInfo>("app_info")
      .then((result) => (info = result))
      .catch(() => (info = null));
    showWakeSettings()
      .then((settings) => (canBeWoken = settings !== null))
      .catch(() => (canBeWoken = false));
  });
</script>

<PageFrame title={t(locale, "moreTitle")}>
  <ul>
    {#each entries as [page, label] (page)}
      <li>
        <button class="row" onclick={() => onopen(page)}>
          {t(locale, label)}
        </button>
      </li>
    {/each}
  </ul>

  <footer>
    {#if info}
      <p>{t(locale, "version")} {info.version}</p>
    {/if}
    <SpikeLinks />
  </footer>
</PageFrame>

<style>
  ul {
    list-style: none;
    margin: 1rem 0 0;
    padding: 0;
  }

  li {
    border-bottom: 1px solid var(--line);
  }

  li .row {
    width: 100%;
    margin: 0;
    padding: 0.75rem 0;
    border-radius: 0;
    font-weight: 400;
    text-align: start;
    color: inherit;
    background: transparent;
  }

  footer {
    margin-top: 3rem;
    font-size: 0.8rem;
    opacity: 0.75;
  }
</style>
