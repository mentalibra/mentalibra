<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import PageFrame from "./PageFrame.svelte";
  import { showDevices, type DeviceSummary } from "./pairing.ts";
  import type { HouseholdSummary } from "./setup.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let devices = $state<DeviceSummary[]>([]);

  $effect(() => {
    void showDevices().then((shown) => (devices = shown));
  });
</script>

<PageFrame title={t(locale, "devicesTitle")}>
  <ul>
    {#each devices as device (device.device_id)}
      <li>
        <strong>{device.device_name}</strong>
        <span>{device.member_name || t(locale, "unknownMember")}</span>
        {#if device.is_this_device}
          <em>{t(locale, "thisDeviceMark")}</em>
        {/if}
      </li>
    {/each}
  </ul>
  <button
    class="quiet"
    onclick={() => (current.page = { name: "today", household })}
  >
    {t(locale, "backToToday")}
  </button>
</PageFrame>

<style>
  ul {
    list-style: none;
    padding: 0;
    margin: 1rem 0 0;
  }

  li {
    padding: 0.6rem 0;
    border-bottom: 1px solid color-mix(in srgb, currentColor 20%, transparent);
  }

  span {
    margin-left: 0.6rem;
    opacity: 0.8;
  }

  em {
    margin-left: 0.6rem;
    font-style: normal;
    font-size: 0.85em;
    padding: 0.05em 0.5em;
    border: 1px solid currentColor;
    border-radius: 0.7em;
  }
</style>
