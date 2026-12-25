<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import type { DeviceSummary } from "./pairing.ts";
  import { devicesOfPerson, findCompanions } from "./removal.ts";

  let {
    devices,
    target,
    busy,
    onremove,
    oncancel,
  }: {
    devices: DeviceSummary[];
    target: DeviceSummary;
    busy: boolean;
    onremove: (deviceIds: string[]) => void;
    oncancel: () => void;
  } = $props();

  const locale = pickLocale(navigator.language);
  const companions = $derived(findCompanions(devices, target));
  const ofPerson = $derived(devicesOfPerson(devices, target));
  const shown = $derived([...companions.own, ...companions.others]);
  let showsPerson = $state(false);
  const further = $derived(
    ofPerson.filter(
      (device) =>
        device.device_id !== target.device_id && !shown.includes(device),
    ),
  );
  // svelte-ignore state_referenced_locally
  let selected = $state([
    target.device_id,
    ...findCompanions(devices, target).own.map((device) => device.device_id),
  ]);
  const hasMoreOfPerson = $derived(
    ofPerson.some((device) => !selected.includes(device.device_id)),
  );

  function selectPerson() {
    showsPerson = true;
    const ids = ofPerson.map((device) => device.device_id);
    selected = [...new Set([...selected, ...ids])];
  }
</script>

{#snippet choices(title: string | null, list: DeviceSummary[])}
  {#if list.length > 0}
    <fieldset disabled={busy}>
      {#if title}
        <legend>{title}</legend>
      {/if}
      {#each list as device (device.device_id)}
        <label>
          <input
            type="checkbox"
            value={device.device_id}
            bind:group={selected}
          />
          {device.device_name}
          <span>{device.member_name || t(locale, "unknownMember")}</span>
        </label>
      {/each}
    </fieldset>
  {/if}
{/snippet}

<p>{t(locale, "confirmDeviceRemoval")}</p>
{@render choices(t(locale, "ownCompanions"), companions.own)}
{@render choices(t(locale, "otherCompanions"), companions.others)}
{#if showsPerson}
  {@render choices(null, further)}
{/if}
{#if hasMoreOfPerson}
  <button class="quiet" disabled={busy} onclick={selectPerson}>
    {t(locale, "selectWholePerson")}
  </button>
{/if}
<button disabled={busy} onclick={() => onremove([...selected])}>
  {selected.length > 1
    ? t(locale, "removeDevices").replace("{count}", String(selected.length))
    : t(locale, "removeDevice")}
</button>
<button class="quiet" disabled={busy} onclick={oncancel}>
  {t(locale, "cancelDeviceRemoval")}
</button>

<style>
  fieldset {
    display: grid;
    gap: 0.4rem;
    margin: 0 0 0.75rem;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    margin-bottom: 0.3rem;
  }

  label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }

  span {
    opacity: 0.8;
  }
</style>
