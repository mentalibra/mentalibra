<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    deviceCountText,
    showHousehold,
    splitMembers,
    type HouseholdMembersSummary,
  } from "./members.ts";
  import MemberMergeView from "./MemberMergeView.svelte";
  import PageFrame from "./PageFrame.svelte";
  import PersonForm from "./PersonForm.svelte";
  import type { HouseholdSummary } from "./setup.ts";

  type Props = { household: HouseholdSummary; ondevices: () => void };

  let { household, ondevices }: Props = $props();

  const locale = pickLocale(navigator.language);
  let shown = $state<HouseholdMembersSummary | null>(null);
  let failed = $state(false);
  /** The person whose form is open, or "new". */
  let editing = $state<string | null>(null);
  /** The former member who is being merged. */
  let merging = $state<string | null>(null);
  let notice = $state<string | null>(null);
  const groups = $derived(splitMembers(shown?.members ?? []));

  function load() {
    failed = false;
    return showHousehold()
      .then((summary) => (shown = summary))
      .catch(() => (failed = true));
  }

  const close = () => (editing = null);

  function finish() {
    close();
    void load();
  }

  function startMerging(memberId: string) {
    notice = null;
    merging = memberId;
  }

  function showMerged(summary: HouseholdMembersSummary, name: string) {
    shown = summary;
    merging = null;
    notice = t(locale, "membersMerged").replace("{name}", () => name);
  }

  function showUnavailable() {
    merging = null;
    notice = t(locale, "mergeMembersUnavailable");
    void load();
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
        <li class:editing={member.device_count === 0}>
          <button class="row" onclick={ondevices}>
            <strong>{member.name}</strong>
            {#if member.is_me}<em>{t(locale, "me")}</em>{/if}
            <span>{deviceCountText(locale, member.device_count)}</span>
          </button>
          {#if merging === member.member_id}
            <MemberMergeView
              former={member}
              present={groups.present}
              onmerged={showMerged}
              onunavailable={showUnavailable}
              oncancel={() => (merging = null)}
            />
          {:else if groups.absent.includes(member)}
            <button
              class="quiet"
              disabled={merging !== null}
              onclick={() => startMerging(member.member_id)}
            >
              {t(locale, "isBackAgain")}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if notice}<p role="status">{notice}</p>{/if}
    {#if groups.present.length > 1}
      <details>
        <summary>{t(locale, "lostDeviceQuestion")}</summary>
        <p>{t(locale, "lostDeviceHint")}</p>
        <button class="quiet" onclick={ondevices}>
          {t(locale, "devicesTitle")}
        </button>
      </details>
    {/if}

    <h2>{t(locale, "caredForPersons")}</h2>
    <p>{t(locale, "caredForPersonsIntro")}</p>
    <ul>
      {#each shown.cared_for_persons as person (person.person_id)}
        <li class:editing={editing === person.person_id}>
          {#if editing === person.person_id}
            <PersonForm {person} onfinished={finish} onclose={close} />
          {:else}
            <button
              class="row"
              disabled={editing !== null}
              onclick={() => (editing = person.person_id)}
            >
              <strong>{person.name}</strong>
              <span>{t(locale, "edit")}</span>
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if editing === "new"}
      <PersonForm onfinished={finish} onclose={close} />
    {:else if editing === null}
      <button class="quiet" onclick={() => (editing = "new")}>
        {t(locale, "addCaredForPerson")}
      </button>
    {/if}
  {/if}
</PageFrame>

<style>
  ul {
    list-style: none;
    margin: 1rem 0 0;
    padding: 0;
  }

  li.editing {
    padding-bottom: 1.25rem;
  }

  details {
    margin-top: 1rem;
  }

  h2 {
    font-size: 1.25rem;
    margin: 2rem 0 0;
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
