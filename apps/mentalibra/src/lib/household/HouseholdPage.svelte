<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    deviceCountText,
    showHousehold,
    type HouseholdMembersSummary,
  } from "./members.ts";
  import PageFrame from "./PageFrame.svelte";
  import type { HouseholdSummary } from "./setup.ts";

  type Props = { household: HouseholdSummary; ondevices: () => void };

  let { household, ondevices }: Props = $props();

  const locale = pickLocale(navigator.language);
  let shown = $state<HouseholdMembersSummary | null>(null);
  let failed = $state(false);

  function load() {
    failed = false;
    return showHousehold()
      .then((summary) => (shown = summary))
      .catch(() => (failed = true));
  }

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });
</script>

<PageFrame title={shown?.household_name || t(locale, "householdTitle")}>
  {#if failed}
    <p role="alert">{t(locale, "householdNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if shown}
    <ul>
      {#each shown.members as member (member.member_id)}
        <li>
          <button class="row" onclick={ondevices}>
            <strong>{member.name}</strong>
            {#if member.is_me}<em>{t(locale, "me")}</em>{/if}
            <span>{deviceCountText(locale, member.device_count)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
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
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.2rem 0.6rem;
    width: 100%;
    margin: 0;
    padding: 0.75rem 0;
    border-radius: 0;
    font-weight: 400;
    text-align: start;
    color: inherit;
    background: transparent;
  }

  em {
    font-style: normal;
    font-size: 0.85em;
    opacity: 0.8;
  }

  span {
    margin-left: auto;
    font-size: 0.9em;
    opacity: 0.8;
  }
</style>
