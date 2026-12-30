<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    mergeMembers,
    type HouseholdMembersSummary,
    type MemberSummary,
  } from "./members.ts";

  type Props = {
    former: MemberSummary;
    present: MemberSummary[];
    onmerged: (shown: HouseholdMembersSummary, name: string) => void;
    onunavailable: () => void;
    oncancel: () => void;
  };

  let { former, present, onmerged, onunavailable, oncancel }: Props = $props();

  const locale = pickLocale(navigator.language);
  let chosen = $state<MemberSummary | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function merge(member: MemberSummary) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await mergeMembers(former.member_id, member.member_id);
      if (outcome.kind === "Merged") onmerged(outcome.value, member.name);
      else onunavailable();
    } catch {
      problem = "mergeMembersFailed";
    } finally {
      busy = false;
    }
  }
</script>

{#if chosen}
  {@const member = chosen}
  <p>
    {t(locale, "mergeMembersConfirm")
      .replace("{former}", () => former.name)
      .replace("{name}", () => member.name)}
  </p>
  <button disabled={busy} onclick={() => merge(member)}>
    {t(locale, "mergeMembers")}
  </button>
{:else}
  <p>{t(locale, "whoIsItToday").replace("{name}", () => former.name)}</p>
  {#each present as member (member.member_id)}
    <button class="quiet" onclick={() => (chosen = member)}>
      {member.name}{#if member.is_me}&nbsp;({t(locale, "me")}){/if}
    </button>
  {/each}
{/if}
<button class="quiet" disabled={busy} onclick={oncancel}>
  {t(locale, "cancel")}
</button>
{#if problem}<p role="alert">{t(locale, problem)}</p>{/if}
