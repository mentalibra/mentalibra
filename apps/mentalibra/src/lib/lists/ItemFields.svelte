<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import Field from "#lib/household/Field.svelte";
  import type { Urgency } from "./lists.ts";

  // Where to buy something, and how soon.
  type Props = {
    knownStores: string[];
    store: string;
    urgency: Urgency | null;
    /** Too long. */
    problem?: string;
  };

  let {
    knownStores,
    store = $bindable(),
    urgency = $bindable(),
    problem,
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  const urgencies: [Urgency, MessageKey][] = [
    ["Soon", "urgencySoon"],
    ["SomeTime", "urgencySomeTime"],
  ];
  const same = (one: string, other: string) =>
    one.trim().toLowerCase() === other.trim().toLowerCase();
</script>

<div class="chips" role="group" aria-label={t(locale, "itemUrgency")}>
  {#each urgencies as [name, label] (name)}
    <button
      type="button"
      class="quiet"
      aria-pressed={urgency === name}
      onclick={() => (urgency = urgency === name ? null : name)}
    >
      {t(locale, label)}
    </button>
  {/each}
</div>
<Field
  label={t(locale, "itemStore")}
  {problem}
  bind:value={store}
  autocomplete="off"
/>
{#if knownStores.length > 0}
  <div class="chips" role="group" aria-label={t(locale, "knownStores")}>
    {#each knownStores as name (name)}
      <button
        type="button"
        class="quiet"
        aria-pressed={same(store, name)}
        onclick={() => (store = same(store, name) ? "" : name)}
      >
        {name}
      </button>
    {/each}
  </div>
{/if}
